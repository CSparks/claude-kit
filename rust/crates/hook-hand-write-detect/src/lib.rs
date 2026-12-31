//! PreToolUse and PostToolUse (Bash, PowerShell): files a shell call changed that change another way. The call has run by
//! then, so the refusal is a message to the agent. Before the call the check only notes the tree and never refuses.
//!
//! Source and the frozen legacy folder join the session's hand-write ledger, which holds them back at the commit. The work
//! store and the project registry are only named. `tree-changes` says what changed and whether another writer may have
//! done it; for such a file nobody is blamed.

use hook_core::{Answer, Budget, Call, Check, Event, Verdict};
use hook_legacy_freeze_gate::new_references;
use kit_base::exec::git_try;
use kit_shell::source_path::is_source_path;
use kit_store::block_triage::triage_footer;
use kit_store::config::legacy_dir;
use kit_store::exclusions::{exclude_footer, path_excluded};
use kit_store::frameworks::hand_writes::{add_hand_writes, hold_remedy};
use tree_changes::{drop_saved_elsewhere, Changes, Kind};

pub mod landed;

use landed::take_landed_edits;

pub const CHECK: &dyn Check = &HandWriteDetect;

const SOURCE: &str = "source-shell-write";
const LEGACY: &str = "legacy-freeze";
const STORE: &str = "store-shell-write";
const REGISTRY: &str = "registry-write";
const MANIFESTS: [&str; 2] = ["Cargo.toml", "package.json"];
const SHOWN_MAX: usize = 10;
const LOST: &str = "What this shell call changed is not known: no record of its start is held, since the hook service started while it ran or no service answers (check-id source-shell-write).";
const HELD: &str = "a commit is refused that holds a source file changed since the call began and not saved by an Edit or Write.";

pub struct HandWriteDetect;

/// Files of one class, and what the agent does about them.
struct Finding {
    check: &'static str,
    title: &'static str,
    files: Vec<String>,
    remedy: String,
}

impl Finding {
    fn text(&self) -> String {
        let shown: Vec<String> = self.files.iter().take(SHOWN_MAX).map(|file| format!("  {file}")).collect();
        let more = match self.files.len().saturating_sub(SHOWN_MAX) {
            0 => String::new(),
            rest => format!("\n  +{rest} more"),
        };
        format!("\nHAND WRITE: this shell call changed {} (check-id {}):\n{}{more}\n  {}\n", self.title, self.check, shown.join("\n"), self.remedy)
    }
}

fn below(rel: &str, dir: &str) -> bool {
    !dir.is_empty() && rel.to_lowercase().starts_with(&format!("{}/", dir.to_lowercase()))
}

/// The changed manifest points into the legacy folder where the committed one does not. Git is asked only for one that does.
fn joins_legacy(root: &str, legacy: &str, rel: &str, call: &Call) -> bool {
    if legacy.is_empty() || !MANIFESTS.contains(&rel.rsplit('/').next().unwrap_or("")) {
        return false;
    }
    let file = format!("{root}/{rel}");
    let Ok(text) = std::fs::read_to_string(&file) else { return false };
    let adds = |kept: &str| !new_references(root, legacy, &file, &text, kept, &call.env).is_empty();
    adds("") && adds(&git_try(&["show", &format!("HEAD:{rel}")], root, &call.env).out)
}

/// What the call is told of, and the source files it is not blamed for that the commit holds until an edit accounts for them.
fn findings(changes: &Changes, call: &Call) -> (Vec<Finding>, Vec<String>) {
    let root = changes.root.as_str();
    let legacy = if root.is_empty() { String::new() } else { legacy_dir(root) };
    let mut found = Vec::new();
    let mut add = |check, title, mut files: Vec<String>, remedy: String| {
        files.retain(|rel| root.is_empty() || !path_excluded(root, check, rel));
        if !files.is_empty() {
            found.push(Finding { check, title, files, remedy });
        }
    };
    // A file that only moved holds text that was judged where it lay. One the call also committed is named like any other:
    // the commit was judged before the call wrote it.
    let written = || changes.written.iter().chain(&changes.committed);
    let own = || written().filter(|file| changes.kind == Kind::Unlisted && !file.shared && file.from.is_none()).map(|file| &file.rel);
    let gone = changes.gone.iter().chain(&changes.committed_gone).filter(|file| changes.kind == Kind::Unlisted && !file.shared).map(|file| &file.rel);
    let mut source: Vec<String> = own().filter(|rel| !below(rel, &legacy) && is_source_path(rel, &call.env)).cloned().collect();
    // Asked only about a file that would be named: reading the ledger again and the transcripts is the dear part.
    let mut open = take_landed_edits(root, &mut source, changes.start_ms, call);
    open.retain(|rel| !path_excluded(root, SOURCE, rel));
    drop_saved_elsewhere(root, &mut source, changes.start_ms, call);
    add(
        SOURCE,
        "source by hand",
        source,
        format!(
            "The call has run and the files stay as they are. Save each one through Edit or Write, where the pre-write checks read it: that clears it.\n  {}\n  Not your change: leave the file out of your commit.",
            hold_remedy(false).join("\n  ")
        ),
    );
    add(
        LEGACY,
        "frozen legacy code",
        own().chain(gone).filter(|rel| below(rel, &legacy)).cloned().collect(),
        "Retired code stays for reference: undo your change. A commit that holds it is refused. A change to behaviour is written outside that folder.".to_string(),
    );
    add(
        LEGACY,
        "a manifest that now points into the frozen legacy folder",
        // The tool that rewrites a manifest is the writer here: `cargo add`, `npm install`.
        written().filter(|file| changes.kind != Kind::Builder && !file.shared && file.from.is_none() && !below(&file.rel, &legacy)).map(|file| &file.rel).filter(|rel| joins_legacy(root, &legacy, rel, call)).cloned().collect(),
        "Retired code stays for reference and nothing uses it. Take the entry out with Edit: until then a commit that holds the file is refused.".to_string(),
    );
    add(
        STORE,
        "the .ai work store by hand",
        changes.store.clone(),
        "Undo your change and make it with the verb that owns the file (t, cap, rem), which mints ids, stamps history and refreshes the views.".to_string(),
    );
    add(
        REGISTRY,
        "the machine registry",
        if changes.registry { vec!["claude-kit-projects.json".to_string()] } else { Vec::new() },
        "It names the folders kit scripts trust, and an agent never changes it. Stop and tell the maintainer what changed.".to_string(),
    );
    (found, open)
}

fn hold(call: &Call, changes: &Changes, found: &[Finding], open: &[String]) {
    let session = call.payload.session_id();
    let owner = format!("{}:{}", tree_changes::slot_of(call), std::process::id());
    let named = found.iter().filter(|finding| matches!(finding.check, SOURCE | LEGACY)).map(|finding| finding.files.as_slice());
    for files in named.chain([open]) {
        add_hand_writes(&tree_changes::turns_of(call), &changes.root, session, files, call.clock.now_ms, &owner);
    }
}

impl Check for HandWriteDetect {
    fn name(&self) -> &'static str {
        "hand-write-detect"
    }

    fn check_id(&self) -> &'static str {
        SOURCE
    }

    fn budget(&self) -> Budget {
        // After a call that left a file as the index holds it, the event's one `git status`.
        Budget { ms: 150, starts: 1 }
    }

    fn run(&self, call: &Call) -> Verdict {
        if call.event() == Event::PreToolUse {
            tree_changes::before(call);
            return Ok(Answer::pass());
        }
        let changes = tree_changes::after(call).inspect_err(|_| {
            tree_changes::leave_unjudged(call);
        })?;
        let Some(changes) = changes else {
            let lost = tree_changes::leave_lost(call);
            return Ok(if lost { Answer::pass().context(format!("{LOST} {HELD}")) } else { Answer::pass() });
        };
        let (found, open) = findings(&changes, call);
        hold(call, &changes, &found, &open);
        tree_changes::judged(call);
        let Some(first) = found.first() else { return Ok(Answer::pass()) };
        let footer = if first.check == REGISTRY { triage_footer(&call.transcript()) } else { exclude_footer(first.check, &call.transcript()) };
        Ok(Answer::refuse(found.iter().map(Finding::text).collect::<String>() + &footer))
    }

    /// The call is not stopped for a listing that took too long. After it the commit holds what the call may have
    /// written, until the comparison that still runs is done.
    fn at_limit(&self, call: &Call) -> Answer {
        if call.event() == Event::PreToolUse {
            tree_changes::before_is_late(call);
            return Answer::pass();
        }
        let held = if tree_changes::leave_unjudged(call) { format!(" Until they are: {HELD}") } else { String::new() };
        Answer::pass().context(format!("The files this shell call changed were not compared yet: the check ran out of time or crashed (check-id {SOURCE}).{held}"))
    }

    fn call_refused(&self, call: &Call) {
        if call.event() == Event::PreToolUse {
            tree_changes::forget(call);
        }
    }
}
