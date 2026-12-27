//! PreToolUse (Write|Edit): the write-time guard of a shared checkout (hooks/holder-beat.mjs). It refuses three
//! collisions, each per file or per build: another session's uncommitted change to the file, another agent's, and a
//! cargo build of another writer compiling its crate. A passing edit beats the session's hold and claims the file.
//! It runs on every edit outside the work store; a file in no repo leaves first.
//!
//! It starts nothing for a file no other session or agent has recorded. For a recorded one git runs once per new HEAD to
//! learn whether that write was committed, and to see whether a write not yet committed is still there.

mod batch_continue;

use hook_core::{Answer, Budget, Call, Check, Verdict};
use hook_file_rules::broken_crates::{left_broken_note, repairs_own_broken_crate, LeftBroken, Markers};
use hook_file_rules::unreachable_source::is_unreachable_source;
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::repo_fs::head_commit;
use kit_base::paths;
use kit_broker::builds::batch_refusal::{batch_starts_over, edit_key, note_batch_refusal, refused_earlier_in_batch};
use kit_broker::slots::build_write_hold::{
    batch_refusal_message, build_hold_conflict, build_hold_message, is_held_kind, note_edit_in_flight, note_refused_edit, HoldContext, Refusal,
};
use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_store::agent_claims::{claim_conflicts, claim_message};
use kit_store::checkout_holder::{holders_dir, Beat, Claim, Holders};
use kit_store::dispatch::live_claims::overlapping_holders;
use kit_store::exclusions::{exclude_footer, path_excluded};
use kit_store::frameworks::turn_writes::repo_relative;
use kit_store::session_overlap::{overlap_lines, OverlapQuery};
use kit_store::tool_writes::writer_id;
use kit_store::turn_state::TurnStore;
use serde_json::Value;
use tree_changes::turns_of;

use crate::batch_continue::{continues_landed_batch, Batch};

pub const CHECK: &dyn Check = &HolderBeat;

const HOLDER_CHECK: &str = "checkout-holder";
/// pre-write records the edit it lets through at about this moment; earlier edits are the writer's own history.
const PREDICTED_WRITE_SLACK_MS: i64 = 1000;

pub struct HolderBeat;

struct Edit<'a> {
    call: &'a Call,
    tree: String,
    file: String,
    rel: String,
    session: &'a str,
    agent: String,
    holders: Holders,
    turns: TurnStore,
}

struct Refused {
    text: String,
    /// The session's ledger must disown the path.
    session: bool,
    /// The files of the build that holds it.
    build: Option<Vec<String>>,
}

impl Check for HolderBeat {
    fn name(&self) -> &'static str {
        "holder-beat"
    }

    fn check_id(&self) -> &'static str {
        HOLDER_CHECK
    }

    /// The holders, the claims and the builds that run are read from their files at every edit.
    fn budget(&self) -> Budget {
        Budget { ms: 100, starts: 0 }
    }

    fn run(&self, call: &Call) -> Verdict {
        let input = call.payload.tool_input();
        let file = ["file_path", "path"].iter().find_map(|key| input.get(*key).and_then(Value::as_str).filter(|f| !f.is_empty())).unwrap_or("");
        let session = call.payload.session_id();
        if file.is_empty() || session.is_empty() {
            return Ok(Answer::pass());
        }
        let file = jspath::resolve(Style::native(), &call.cwd, &[file]);
        if !is_local(&file, Style::native()) || paths::is_store_path(&file) {
            return Ok(Answer::pass());
        }
        let tree = paths::git_root_of_file(&file, &call.env);
        if tree.is_empty() {
            return Ok(Answer::pass());
        }
        let rel = repo_relative(&file, &call.env);
        let edit = Edit { call, tree, file, rel, session, agent: call.agent(), holders: Holders { dir: holders_dir(&call.env) }, turns: turns_of(call) };
        edit.judge()
    }
}

impl Edit<'_> {
    fn at(&self) -> HoldContext<'_> {
        let call = self.call;
        HoldContext { cwd: &call.cwd, env: &call.env, kit_root: &call.kit_root, now_ms: call.clock.now_ms, unreachable: &is_unreachable_source }
    }

    fn judge(&self) -> Verdict {
        let call = self.call;
        let now = call.clock.now_ms;
        let writer = writer_id(self.session, &self.agent);
        if !self.rel.is_empty() && !path_excluded(&self.tree, HOLDER_CHECK, &self.file) {
            if let Some(refused) = self.refusal(&writer)? {
                if refused.session {
                    self.holders.refuse_edit(&self.tree, self.session, &self.rel, now);
                }
                if let Some(scope) = &refused.build {
                    note_refused_edit(&self.file, &writer, self.at());
                    let _ = note_batch_refusal(&self.file, &writer, scope, &edit_key(call.payload.tool_input()), now, &call.env);
                }
                return Ok(Answer::refuse(refused.text));
            }
        }
        // A window that cannot be held lapses on its own.
        let _ = note_edit_in_flight(&self.file, &writer, self.at());
        let label = match (self.agent.is_empty(), call.payload.text("agent_type")) {
            (true, _) => "main thread",
            (false, "") => "subagent",
            (false, kind) => kind,
        };
        let origin = paths::git_root(&call.cwd, &call.env);
        let head = head_commit(&self.tree);
        self.holders.beat(&Beat { tree: &self.tree, session: self.session, label, agent: &self.agent, origin: &origin, edited: &self.rel, now_ms: now });
        self.holders.claim_file(&Claim { tree: &self.tree, session: self.session, agent: &self.agent, label, rel: &self.rel, head: &head, now_ms: now });
        Ok(Answer::pass())
    }

    fn footer(&self) -> String {
        exclude_footer(HOLDER_CHECK, &self.call.transcript())
    }

    /// The refusal for this write. An agent's claim is asked first: it names the agent and outlives the session's.
    fn refusal(&self, writer: &str) -> Result<Option<Refused>, hook_core::CheckError> {
        let call = self.call;
        let (tree, rel, now, env) = (self.tree.as_str(), self.rel.as_str(), call.clock.now_ms, &call.env);
        let told = |text: String, session: bool| Ok(Some(Refused { text, session, build: None }));
        let claimants = claim_conflicts(&self.holders, tree, self.session, &self.agent, rel, now, env)?;
        if !claimants.is_empty() {
            return told(claim_message(rel, tree, &claimants, &self.footer(), self.agent.is_empty()), true);
        }
        let paths = [self.rel.clone()];
        // Which session's kit script wrote a file is not known here (kit-script-writes.mjs has no port): the hold stands.
        let authored_by_other = |_: &str, _: &str, _: &str| false;
        let query = OverlapQuery { holders: &self.holders, turns: &self.turns, tree, session: self.session, paths: &paths, now_ms: now, env, authored_by_other: &authored_by_other };
        let sessions = overlapping_holders(&query, &self.agent, &content_hash_of)?;
        if !sessions.is_empty() {
            let mut lines = vec![format!("BLOCKED: another live session has uncommitted changes to {rel} (KIT-D155)."), format!("  tree: {tree}")];
            lines.extend(overlap_lines(&sessions, now));
            lines.extend(["", "Two sessions writing one file lose work. Wait until that session commits it, or send it the change.", "Sessions on other files raise no flag here."].map(String::from));
            lines.push(self.footer());
            return told(lines.join("\n"), true);
        }
        let hold = build_hold_conflict(&self.file, writer, None, self.at())?;
        let markers = Markers::of(env);
        if repairs_own_broken_crate(&markers, &self.file, writer, &call.cwd, now) {
            return Ok(None);
        }
        let Some(hold) = hold else {
            if batch_starts_over(writer, &edit_key(call.payload.tool_input()), now, env)? {
                return Ok(None);
            }
            let earlier = refused_earlier_in_batch(&self.file, writer, now, env)?.filter(|_| is_held_kind(&self.file, self.at()));
            return Ok(earlier.map(|earlier| Refused { text: batch_refusal_message(rel, &earlier, &self.footer(), writer, self.at()), session: false, build: None }));
        };
        if continues_landed_batch(&Batch { tree, file: &self.file, writer, hold: &hold, now_ms: now }, &self.turns, env) {
            return Ok(None);
        }
        let checks_root = paths::git_root(&call.cwd, env);
        let left = LeftBroken { tree, checks_root: &checks_root, file: &self.file, writer, not_after: now - PREDICTED_WRITE_SLACK_MS, cwd: &call.cwd, now_ms: now };
        let extra = left_broken_note(&markers, &self.turns, &left, env);
        let footer = self.footer();
        let refusal = Refusal { file: rel, abs_file: &self.file, hold: &hold, footer: &footer, writer, extra: &extra };
        let scope = hold.get("scope").and_then(Value::as_array).map(|list| list.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default();
        Ok(Some(Refused { text: build_hold_message(&refusal, self.at()), session: false, build: Some(scope) }))
    }
}
