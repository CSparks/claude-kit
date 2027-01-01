//! PreToolUse (Write|Edit): the write-time guard of a shared checkout (hooks/holder-beat.mjs). It guards against three
//! collisions, each per file or per build. Another session's or agent's uncommitted change to the file refuses the edit at
//! once. A cargo build compiling its crate, whoever started it, holds the edit back until that build ends, and refuses it
//! when the wait reaches its cap (`hold_wait`, KIT-D240). A passing edit beats the session's hold and claims the file.
//! Every edit that waited, was refused or was let in beside a build of its crate is logged (`wait_log`). It runs on every
//! edit outside the work store; a file in no repo leaves first.
//!
//! It starts nothing for a file no other session or agent has recorded, and nothing while it waits. For a recorded one git
//! runs once per new HEAD to learn whether that write was committed, and to see whether a write not yet committed is still
//! there.

mod edit_wait;
mod foreign_paths;
pub mod hold_wait;
mod local_names;
mod module_imports;
mod removed_in_use;
pub mod stopped;
#[cfg(test)]
mod tests;
pub mod wait_log;

use std::cell::RefCell;
use std::rc::Rc;

use hook_core::{Answer, Budget, Call, Check, CheckError, Event, Verdict};
use hook_file_rules::broken_crates::{left_broken_note, LeftBroken, Markers};
use hook_file_rules::unreachable_source::is_unreachable_source;
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_base::local_path::LocalPath;
use kit_base::repo_fs::head_commit;
use kit_base::paths;
use kit_broker::build_globs::is_build_input;
use kit_broker::builds::batch_refusal::{batch_starts_over, edit_key, note_message_refusal, refusal_of_message, refused_earlier_in_batch};
use kit_broker::slots::build_slot_dir::slot_dir;
use kit_broker::slots::build_slot_store::live_holds;
use kit_broker::slots::build_write_hold::{batch_refusal_message, compiling_holds, hold_beside_tests, is_held_kind, is_writing, mark_admitted, note_edit_in_flight, still_held_message, unmark_admitted, HoldContext};
use kit_broker::slots::grant_turn::{GrantTurn, TURN_WAIT};
use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_store::agent_claims::{claim_conflicts_while, claim_message, describe_writer};
use kit_store::checkout_holder::{holders_dir, Beat, Claim, Entry, Holders};
use kit_store::dispatch::live_claims::overlapping_holders;
use kit_store::exclusions::{exclude_footer, path_excluded};
use kit_store::frameworks::turn_writes::repo_relative;
use kit_store::hook_limits::hook_limit_ms;
use kit_store::session_overlap::{overlap_lines, OverlapQuery};
use kit_store::subagent_transcript::{sent, MessageEdits, Sent};
use kit_store::tool_writes::{hash_of, writer_id};
use kit_store::turn_state::TurnStore;
use serde_json::Value;
use tree_changes::turns_of;

mod whole_message;

use crate::hold_wait::{waited_ms, with_log_fault};
use crate::wait_log::{outcome, EditLog};

pub const CHECK: &dyn Check = &HolderBeat;

const HOLDER_CHECK: &str = "checkout-holder";
/// The refusal of an item taken away from under its uses, excluded apart from the rest of the guard.
const REMOVAL_CHECK: &str = "removed-in-use";
/// The name its limit is listed under.
const SCRIPT: &str = "holder-beat.mjs";
/// The holders, the claims and the builds that run are read from their files at every edit.
const BUDGET_MS: u32 = 100;
/// pre-write records the edit it lets through at about this moment; earlier edits are the writer's own history.
const PREDICTED_WRITE_SLACK_MS: i64 = 1000;
/// The folder of the slot folder whose turns admit one edit of a file at a time.
const CLAIM_TURN_DIR: &str = "claim-turn";
const CLAIM_TURN_BUCKET: usize = 2;
/// How long a claim on an unmarked file counts before its write shows.
const UNMARKED_WRITE_MS: i64 = 5000;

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
    /// The time of the judgement: the event's, plus what the edit has waited since.
    now: i64,
    /// A build of the file's crate that does not keep the edit out, and why.
    beside: Option<(Value, &'static str)>,
    /// The edits of the call's message, with the size of the transcript they were read from.
    read_message: RefCell<Option<(u64, Option<Rc<MessageEdits>>)>>,
}

/// Why the edit may not land now.
enum Refused {
    /// Another writer's change to the file; the session's ledger must disown the path.
    SameFile { text: String, others: Vec<String> },
    /// An earlier edit of the batch was refused.
    Batch { text: String },
    /// The record of a build that compiles the file.
    Held(Value),
    /// Another edit of the message is of a file another writer holds.
    Message { text: String, others: Vec<String> },
}

/// A refusal's text without the claim that another writer started the build: it may be the writer's own.
fn any_writers(text: String) -> String {
    text.replacen("another writer's cargo build", "a cargo build", 1)
}

impl Check for HolderBeat {
    fn name(&self) -> &'static str {
        "holder-beat"
    }

    fn check_id(&self) -> &'static str {
        HOLDER_CHECK
    }

    fn budget(&self) -> Budget {
        Budget { ms: BUDGET_MS, starts: 0 }
    }

    fn waited_ms(&self, call: &Call) -> u32 {
        waited_ms(call)
    }

    fn run(&self, call: &Call) -> Verdict {
        match Edit::of(call) {
            Some(mut edit) => edit.judge(),
            None => Ok(Answer::pass()),
        }
    }

    /// The edit another check refused never lands, so no build waits for it.
    fn call_refused(&self, call: &Call) {
        if call.event() == Event::PreToolUse && !is_gate_dry_run(&call.env) {
            if let Some(edit) = Edit::of(call) {
                edit.unmark_the_message(&writer_id(edit.session, &edit.agent));
            }
        }
    }

    /// A check cut off or crashed lets no write into a build.
    fn at_limit(&self, call: &Call) -> Answer {
        let Some(mut edit) = Edit::of(call).filter(Edit::is_guarded) else { return Answer::pass() };
        let limit = hook_limit_ms(SCRIPT, &call.env) as i64;
        edit.now = edit.now.saturating_add(limit);
        match compiling_holds(&edit.file, None, edit.at()).as_deref() {
            Ok([hold, ..]) => Answer::refuse(edit.held_text(hold, u64::try_from(limit / 1000).unwrap_or(0), &[])),
            _ => Answer::pass(),
        }
    }
}

impl<'a> Edit<'a> {
    /// The edit of the call; None for a call that writes no guarded kind of file.
    fn of(call: &'a Call) -> Option<Edit<'a>> {
        let input = call.payload.tool_input();
        let file = ["file_path", "path"].iter().find_map(|key| input.get(*key).and_then(Value::as_str).filter(|f| !f.is_empty()))?;
        Edit::writing(call, file)
    }

    /// An edit of `file` as the writer of the call would send it.
    fn writing(call: &'a Call, file: &str) -> Option<Edit<'a>> {
        let session = call.payload.session_id();
        if session.is_empty() {
            return None;
        }
        let file = LocalPath::of(file, &call.cwd).filter(LocalPath::stays_local)?.into_string();
        if paths::is_store_path(&file) {
            return None;
        }
        let tree = paths::git_root_of_file(&file, &call.env);
        if tree.is_empty() {
            return None;
        }
        let rel = repo_relative(&file, &call.env);
        let (holders, turns, now) = (Holders { dir: holders_dir(&call.env) }, turns_of(call), call.clock.now_ms);
        Some(Edit { call, tree, file, rel, session, agent: call.agent(), holders, turns, now, beside: None, read_message: RefCell::default() })
    }

    fn at(&self) -> HoldContext<'_> {
        let call = self.call;
        HoldContext { cwd: &call.cwd, env: &call.env, kit_root: &call.kit_root, now_ms: self.now, unreachable: &is_unreachable_source }
    }

    fn is_guarded(&self) -> bool {
        !self.rel.is_empty() && !path_excluded(&self.tree, HOLDER_CHECK, &self.file)
    }

    fn judge(&mut self) -> Verdict {
        let writer = writer_id(self.session, &self.agent);
        let env = &self.call.env;
        if env.timed("beat.guarded", || self.is_guarded()) {
            if let Some(text) = env.timed("beat.batch", || self.follows_a_refusal(&writer))? {
                return Ok(self.refuse(Refused::Batch { text }));
            }
            if let Some(text) = env.timed("beat.removal", || self.strands_uses()) {
                if let Some(root) = removed_in_use::crate_root(&self.file) {
                    self.hold_back_the_message(&writer, &[root]);
                }
                self.unmark_the_message(&writer);
                let log = EditLog::new(self.call, &self.tree, &self.rel, &self.agent);
                return Ok(with_log_fault(Answer::refuse(text), log.end(outcome::STRANDS, self.now, None, &[])));
            }
            match env.timed("beat.holders", || self.refusal_or_mark(&writer))? {
                None => {}
                Some(Refused::Held(hold)) => return self.wait_out(&writer, hold),
                Some(refused) => return Ok(self.refuse(refused)),
            }
        } else if let Ok(Some(hold)) = self.compiled_by(None) {
            self.beside = Some((hold, outcome::EXCLUDED));
        }
        if let Some(refused) = env.timed("beat.admit", || self.admit(&writer))? {
            return Ok(self.refuse(refused));
        }
        let failed = self.beside.take().and_then(|(hold, why)| {
            EditLog::new(self.call, &self.tree, &self.rel, &self.agent).end(why, self.now, Some(&hold), &[])
        });
        Ok(with_log_fault(Answer::pass(), failed))
    }

    /// What the transcript tells of the message that sends this call.
    fn sent(&self) -> Sent {
        sent(&self.call.transcript(), self.call.payload.tool_use_id())
    }

    /// The refusal of an edit sent after a refused one in the same message.
    fn follows_a_refusal(&self, writer: &str) -> Result<Option<String>, CheckError> {
        if !is_build_input(&self.file) {
            return Ok(None);
        }
        let noted = refusal_of_message(&self.file, writer, || self.sent(), self.now, &self.call.env)?;
        let noted = noted.and_then(|earlier| Some(repo_relative(earlier["file"].as_str()?, &self.call.env)));
        let (refused, later) = self.refused_and_later_of_the_crate();
        let Some(first) = noted.or_else(|| refused.first().cloned()) else { return Ok(None) };
        let mut together = vec![first.clone()];
        for file in refused.into_iter().chain([self.rel.clone()]).chain(later) {
            if !together.contains(&file) {
                together.push(file);
            }
        }
        Ok(Some(format!(
            "BLOCKED: an earlier edit of this message to this crate ({first}) was refused, so {} is refused too (check-id {HOLDER_CHECK}, KIT-T2564, KIT-T2685).\n  The edits of one message stand together: letting the rest through would leave the crate half edited.\n  Once what refused it is cleared (a file the tool calls unread or changed takes a Read), send these again in one new message: {}\n  Send them in an order that compiles at each step: add the new item, move its uses, take the old away last; in one file, one Edit of both. An edit that does not depend on them can go in a new message now.\n{}",
            self.rel,
            together.join(", "),
            self.footer()
        )))
    }

    /// Later edits of this message inside `scope` are refused with this one.
    fn hold_back_the_message(&self, writer: &str, scope: &[String]) {
        if is_gate_dry_run(&self.call.env) {
            return;
        }
        // Without its record the refusal still stands.
        let message = self.sent().message.unwrap_or_default();
        let _ = note_message_refusal(&self.file, writer, &message, scope, self.now, &self.call.env);
    }

    /// The refusal of an edit that takes an item away from under its uses, in a source a build reads.
    fn strands_uses(&self) -> Option<String> {
        if !self.file.ends_with(".rs") || !is_build_input(&self.file) || path_excluded(&self.tree, REMOVAL_CHECK, &self.file) {
            return None;
        }
        let later = || self.later_edits();
        let text = removed_in_use::refusal(&LocalPath::full(&self.file)?, self.call.payload.tool_input(), later, REMOVAL_CHECK)?;
        // Asked last: whether a module chain reaches the file reads the whole crate.
        let footer = exclude_footer(REMOVAL_CHECK, &self.call.transcript());
        (!is_unreachable_source(&self.file)).then(|| format!("{text}\n{footer}"))
    }

    fn held_text(&self, hold: &Value, waited_s: u64, half_edited: &[String]) -> String {
        any_writers(still_held_message(&self.rel, hold, waited_s, half_edited, self.at()))
    }

    fn batch_text(&self, earlier: &Value) -> String {
        any_writers(batch_refusal_message(&self.rel, earlier, &self.footer()))
    }

    /// Refuses without a wait.
    fn refuse(&self, refused: Refused) -> Answer {
        let log = EditLog::new(self.call, &self.tree, &self.rel, &self.agent);
        self.refuse_logged(refused, log, None)
    }

    fn refuse_logged(&self, refused: Refused, log: EditLog, hold: Option<&Value>) -> Answer {
        let (text, ended, others) = match refused {
            Refused::SameFile { text, others } => {
                // The rest of the message is written around this file: it waits with it (KIT-T2565).
                if let Some(root) = removed_in_use::crate_root(&self.file).filter(|_| is_build_input(&self.file)) {
                    self.hold_back_the_message(&writer_id(self.session, &self.agent), &[root]);
                }
                self.holders.refuse_edit(&self.tree, self.session, &self.rel, self.now);
                (text, outcome::SAME_FILE, others)
            }
            Refused::Batch { text } => (text, outcome::BATCH, Vec::new()),
            Refused::Message { text, others } => (text, outcome::SAME_FILE, others),
            // A wait keeps a hold to itself; one that reached here refuses all the same.
            Refused::Held(held) => (self.held_text(&held, 0, &[]), outcome::AT_CAP, Vec::new()),
        };
        self.unmark_the_message(&writer_id(self.session, &self.agent));
        with_log_fault(Answer::refuse(text), log.end(ended, self.now, hold, &others))
    }

    /// The refusal of an edit of a file another writer already waits to edit.
    fn other_waits(&self, other: &str) -> Refused {
        let rel = &self.rel;
        let text = format!(
            "BLOCKED: writer {other} waits to edit {rel} until a build lets it go (check-id {HOLDER_CHECK}).\n  Two writers on one file lose work. Edit another file, or send that writer the change.\n{}",
            self.footer()
        );
        Refused::SameFile { text, others: vec![format!("writer {other}")] }
    }

    /// The edit lands: its window holds builds off until then, and the session and the agent claim the file. Writers judged
    /// at once are admitted one at a time, each asking for the others' claims again; the one that finds one is refused.
    fn admit(&self, writer: &str) -> Result<Option<Refused>, CheckError> {
        // A turn per file, so writers of different files never wait for each other; the name's first letters bound the folders.
        let bucket = &hash_of(self.file.to_lowercase().as_bytes())[..CLAIM_TURN_BUCKET];
        let turn_dir = jspath::join(Style::native(), &[&slot_dir(&self.call.env), CLAIM_TURN_DIR, bucket]);
        std::fs::create_dir_all(&turn_dir)?;
        let turn = GrantTurn::take(&turn_dir, TURN_WAIT)?;
        let late = if turn.is_none() {
            let text = format!("BLOCKED: other writers' edits held the claim turn, so {} was not checked against them (check-id {HOLDER_CHECK}).\n  Send the edit again.", self.rel);
            Some(Refused::SameFile { text, others: Vec::new() })
        } else {
            // Asked here, after any wait, when the transcript holds the most of the message.
            let own = if self.is_guarded() { self.claimed()? } else { None };
            match own {
                Some(refused) => Some(refused),
                None => self.held_later_in_message(writer)?,
            }
        };
        if late.is_some() {
            unmark_admitted(&self.file, writer, self.at());
            return Ok(late);
        }
        self.call.env.timed("beat.admit.claim", || self.claim(writer));
        Ok(None)
    }

    fn claim(&self, writer: &str) {
        let call = self.call;
        let now = self.now;
        // A window that cannot be held lapses on its own.
        let _ = note_edit_in_flight(&self.file, writer, self.at());
        let label = match (self.agent.is_empty(), call.payload.text("agent_type")) {
            (true, _) => "main thread",
            (false, "") => "subagent",
            (false, kind) => kind,
        };
        let origin = paths::git_root(&call.cwd, &call.env);
        let head = head_commit(&self.tree);
        self.holders.beat(&Beat { tree: &self.tree, session: self.session, label, agent: &self.agent, origin: &origin, edited: &self.rel, now_ms: now });
        self.holders.claim_file(&Claim { tree: &self.tree, session: self.session, agent: &self.agent, label, rel: &self.rel, head: &head, now_ms: now });
    }

    fn footer(&self) -> String {
        exclude_footer(HOLDER_CHECK, &self.call.transcript())
    }

    /// A build whose scope holds the file and that still compiles, among `holds` or the running ones. Whether a module chain
    /// reaches the file is not asked: that reads the whole crate.
    fn compiled_by(&self, holds: Option<&[Value]>) -> Result<Option<Value>, CheckError> {
        let reachable = |_: &str| false;
        Ok(compiling_holds(&self.file, holds, HoldContext { unreachable: &reachable, ..self.at() })?.into_iter().next())
    }

    /// The build that keeps the edit out, whoever started it. Without one, `beside` names a build that does not.
    fn holding(&mut self) -> Result<Option<Value>, CheckError> {
        self.beside = None;
        if !is_build_input(&self.file) {
            return Ok(None);
        }
        let holds = live_holds(&slot_dir(&self.call.env), self.now)?;
        if let Some(hold) = self.compiled_by(Some(&holds))? {
            if !is_unreachable_source(&self.file) {
                return Ok(Some(hold));
            }
            self.beside = Some((hold, outcome::UNREACHED));
            return Ok(None);
        }
        let beside_tests = hold_beside_tests(&self.file, &holds, self.at()).cloned();
        let mut at_any_phase = holds.clone();
        at_any_phase.iter_mut().filter_map(Value::as_object_mut).for_each(|hold| {
            hold.remove("phase");
        });
        self.beside = self.compiled_by(Some(&at_any_phase))?.map(|hold| (hold, outcome::PAST_COMPILE)).or(beside_tests.map(|hold| (hold, outcome::TESTS_OF_DEPENDENCY)));
        self.held_for_the_others(&holds)
    }

    /// The refusal for this write. An edit it lets through is marked, which a build that starts from now on waits for.
    fn refusal_or_mark(&mut self, writer: &str) -> Result<Option<Refused>, CheckError> {
        match self.refusal(writer)? {
            None => Ok(self.held_after_mark(writer)?.map(Refused::Held)),
            refused => Ok(refused),
        }
    }

    /// Marks the edit, then looks for a build that took its hold since the last look; an edit that meets one keeps no mark.
    fn held_after_mark(&mut self, writer: &str) -> Result<Option<Value>, CheckError> {
        if is_gate_dry_run(&self.call.env) {
            return Ok(None);
        }
        self.call.env.timed("beat.holders.mark", || {
            mark_admitted(&self.file, writer, self.at())?;
            self.mark_the_message(writer)
        })?;
        let hold = self.holding()?;
        if hold.is_some() {
            self.unmark_waiting(writer);
        }
        Ok(hold)
    }

    /// The refusal for this write by what stands now.
    fn refusal(&mut self, writer: &str) -> Result<Option<Refused>, CheckError> {
        if let Some(taken) = self.taken()? {
            return Ok(Some(taken));
        }
        let hold = self.holding()?;
        let (now, env, edit) = (self.now, &self.call.env, edit_key(self.call.payload.tool_input()));
        let Some(hold) = hold else {
            if batch_starts_over(writer, &edit, now, env)? {
                return Ok(None);
            }
            let earlier = refused_earlier_in_batch(&self.file, writer, now, env)?.filter(|_| is_held_kind(&self.file, self.at()));
            return Ok(earlier.map(|earlier| self.refused_by_batch(writer, &earlier)));
        };
        // Once an edit of the batch was refused, the later ones do not wait to land without it.
        let earlier = refused_earlier_in_batch(&self.file, writer, now, env)?.filter(|earlier| earlier["edit"].as_str() != Some(edit.as_str()));
        Ok(Some(earlier.map_or(Refused::Held(hold), |earlier| self.refused_by_batch(writer, &earlier))))
    }

    /// The refusal by an earlier one still standing. It holds the rest of this message too, which the earlier one may
    /// lapse in the middle of.
    fn refused_by_batch(&self, writer: &str, earlier: &Value) -> Refused {
        let scope = earlier["scope"].as_array().map_or_else(Vec::new, |list| list.iter().filter_map(Value::as_str).map(String::from).collect());
        self.hold_back_the_message(writer, &scope);
        Refused::Batch { text: self.batch_text(earlier) }
    }

    /// The refusal of a file another writer holds a claim on. A claim counts on a clean file while its write is on its way:
    /// by its mark for a file a build reads, by its age for another.
    fn claimed(&self) -> Result<Option<Refused>, CheckError> {
        let (tree, rel, now, env) = (self.tree.as_str(), self.rel.as_str(), self.now, &self.call.env);
        let marked = is_build_input(&self.file);
        let writing = |claimant: &Entry| {
            let field = |key: &str| claimant.get(key).and_then(Value::as_str).unwrap_or("");
            if marked {
                is_writing(&self.file, &writer_id(field("session"), field("agent")), self.at())
            } else {
                claimant.get("beatAt").and_then(Value::as_i64).is_some_and(|beat| now - beat < UNMARKED_WRITE_MS)
            }
        };
        let claimants = claim_conflicts_while(&self.holders, tree, self.session, &self.agent, rel, now, env, &writing)?;
        if claimants.is_empty() {
            return Ok(None);
        }
        let text = claim_message(rel, tree, &claimants, &self.footer(), self.agent.is_empty());
        Ok(Some(Refused::SameFile { text, others: claimants.iter().map(describe_writer).collect() }))
    }

    /// The refusal of a file another writer changed. An agent's claim is asked first: it names the agent and outlives the
    /// session's.
    fn taken(&self) -> Result<Option<Refused>, CheckError> {
        if let Some(claimed) = self.claimed()? {
            return Ok(Some(claimed));
        }
        let (tree, rel, now, env) = (self.tree.as_str(), self.rel.as_str(), self.now, &self.call.env);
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
            let others = sessions.iter().map(|one| describe_writer(&one.holder)).collect();
            return Ok(Some(Refused::SameFile { text: lines.join("\n"), others }));
        }
        Ok(None)
    }

    /// What the writer leaves half edited when this edit is refused.
    fn left_broken(&self, writer: &str) -> Vec<String> {
        let (call, now, env) = (self.call, self.now, &self.call.env);
        let checks_root = paths::git_root(&call.cwd, env);
        let left = LeftBroken { tree: &self.tree, checks_root: &checks_root, file: &self.file, writer, not_after: now - PREDICTED_WRITE_SLACK_MS, cwd: &call.cwd, now_ms: now };
        left_broken_note(&Markers::of(env), &self.turns, &left, env)
    }
}
