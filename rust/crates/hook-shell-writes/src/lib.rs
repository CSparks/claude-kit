//! PreToolUse and PostToolUse (Bash, PowerShell): the files a shell call changed count as its session's own work, so the
//! commit gate does not take them for another writer's. `tree-changes` says what changed; a file an Edit or Write left is
//! credited by the pre-write check and not here. A file two calls may have changed is credited to both sessions.

use std::collections::HashMap;

use hook_core::{Answer, Budget, Call, Check, Event, Verdict};
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::msys_path::msys_to_native;
use kit_base::paths::{adopted, git_root_of_file};
use kit_base::repo_fs::head_commit;
use kit_base::stat_cache::mtime_ms;
use kit_shell::judges::shell_claims::{claimable_paths, Claimable};
use kit_store::checkout_holder::{holders_dir, Claim, Holders};
use kit_store::turn_state::TurnStore;
use serde_json::json;
use tree_changes::{Changes, Kind};

pub const CHECK: &dyn Check = &ShellWrites;

pub struct ShellWrites;

/// The session's writes ledger. `kit_store::frameworks::turn_writes` reads it and has the same record, but asks git for
/// HEAD at every path.
struct Ledger<'a> {
    turns: TurnStore,
    session: &'a str,
    heads: HashMap<String, String>,
}

impl Ledger<'_> {
    fn head(&mut self, root: &str) -> String {
        self.heads.entry(root.to_string()).or_insert_with(|| head_commit(root)).clone()
    }

    fn credit(&mut self, root: &str, rel: &str) {
        let head = self.head(root);
        let safe: String = self.session.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') { c } else { '_' }).collect();
        let record = if head.is_empty() { json!({ "p": rel }) } else { json!({ "p": rel, "h": head }) };
        self.turns.append_record(root, &format!("swrites-{safe}"), &record);
    }
}

/// A removal or a move is also claimed for the writer: it stays staged in the index every writer shares, and the claim
/// has another writer's commit that would take it refused.
fn claim(call: &Call, changes: &Changes, head: &str) {
    let moves: Vec<(String, String)> = changes.written.iter().filter_map(|file| Some((file.rel.clone(), file.from.clone()?))).collect();
    let paths: Vec<String> = changes.gone.iter().map(|file| file.rel.clone()).chain(moves.iter().map(|(to, _)| to.clone())).collect();
    if paths.is_empty() {
        return;
    }
    let holders = Holders { dir: holders_dir(&call.env) };
    let (session, agent, tree, now_ms) = (call.payload.session_id(), call.agent(), changes.root.as_str(), call.clock.now_ms);
    let ask = Claimable { holders: &holders, tree, session, agent: &agent, paths: &paths, moves: &moves, now_ms, env: &call.env };
    let free = if holders.never_written() { paths.clone() } else { claimable_paths(&ask) };
    for rel in &free {
        holders.claim_file(&Claim { tree, session, agent: &agent, label: call.payload.agent_type(), rel, head, now_ms });
    }
}

/// A file the call's own `>` put in another repo, as (root, path).
fn redirected_elsewhere(call: &Call, changes: &Changes) -> Vec<(String, String)> {
    let style = Style::native();
    let landed = |target: String| {
        let native = msys_to_native(&target, call.env.is_windows(), &call.env.temp_dir());
        let file = jspath::resolve(style, call.work_dir(), &[&native]);
        if !is_local(&file, style) || mtime_ms(&std::fs::metadata(&file).ok()?) < changes.start_ms as f64 {
            return None;
        }
        let root = git_root_of_file(&file, &call.env);
        let real = jspath::slashed(&jspath::realpath(&file)?);
        let rel = real.strip_prefix(&root)?.strip_prefix('/')?.to_string();
        (root != changes.root && adopted(&root)).then_some((root, rel))
    };
    tree_changes::redirect_targets(call).into_iter().filter_map(landed).collect()
}

impl Check for ShellWrites {
    fn name(&self) -> &'static str {
        "shell-writes"
    }

    fn check_id(&self) -> &'static str {
        "session-writes"
    }

    fn budget(&self) -> Budget {
        // After a call that changed files, the event's one `git status`.
        Budget { ms: 150, starts: 1 }
    }

    fn run(&self, call: &Call) -> Verdict {
        if call.event() == Event::PreToolUse {
            tree_changes::before(call);
            return Ok(Answer::pass());
        }
        // `hand-write-detect` asks the same and reports a git that could not answer.
        let Ok(Some(changes)) = tree_changes::after(call) else { return Ok(Answer::pass()) };
        let mut ledger = Ledger { turns: tree_changes::turns_of(call), session: call.payload.session_id(), heads: HashMap::new() };
        let root = changes.root.as_str();
        let touched = changes.written.iter().flat_map(|file| std::iter::once(&file.rel).chain(&file.from)).chain(changes.gone.iter().map(|file| &file.rel));
        touched.for_each(|rel| ledger.credit(root, rel));
        for link in changes.gitlinks.iter().filter(|link| adopted(&link.root)) {
            ledger.credit(&link.root, &link.rel);
        }
        for (other, rel) in redirected_elsewhere(call, &changes) {
            ledger.credit(&other, &rel);
        }
        if changes.kind != Kind::Builder && !ledger.turns.dry_run {
            claim(call, &changes, &ledger.head(root));
        }
        Ok(Answer::pass())
    }

    fn call_refused(&self, call: &Call) {
        if call.event() == Event::PreToolUse {
            tree_changes::forget(call);
        }
    }
}
