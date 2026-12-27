//! Submodule pins the session moved and left uncommitted (KIT-T2373). A session's edits and commits inside a
//! submodule, and a shell call that moved its head, put the submodule's path in the project's write ledger; a session
//! with none there starts no git.

use std::path::Path;

use hook_core::Call;
use hook_file_rules::gitlinks::tree_pin;
use kit_base::jspath::{self, Style};
use kit_base::{paths, repo_fs};
use kit_store::frameworks::turn_writes::session_writes;
use tree_changes::turns_of;

const SHORT_SHA: usize = 8;

pub struct MovedPin {
    pub path: String,
    /// The submodule's own folder.
    pub folder: String,
    recorded: String,
    head: String,
}

/// The project root and the submodules in it the session wrote: each holds a `.git` file.
pub fn touched(call: &Call) -> (String, Vec<String>) {
    let root = paths::git_root(&call.cwd, &call.env);
    if root.is_empty() {
        return (root, Vec::new());
    }
    let mut written = session_writes(&turns_of(call), &root, call.payload.session_id());
    written.retain(|path| Path::new(&jspath::join(Style::native(), &[&root, path, ".git"])).is_file());
    (root, written)
}

/// The touched submodules whose checked-out commit the project's HEAD does not record. One git for each.
pub fn moved_pins(call: &Call) -> Vec<MovedPin> {
    let (root, touched) = touched(call);
    touched
        .into_iter()
        .filter_map(|path| {
            let folder = jspath::join(Style::native(), &[&root, &path]);
            let head = repo_fs::head_commit(&folder);
            let recorded = tree_pin(&root, "HEAD", &path, &call.env);
            (!head.is_empty() && !recorded.is_empty() && head != recorded).then_some(MovedPin { path, folder, recorded, head })
        })
        .collect()
}

pub fn message(pins: &[MovedPin]) -> Option<String> {
    let short = |sha: &str| sha.chars().take(SHORT_SHA).collect::<String>();
    let lines: Vec<String> =
        pins.iter().map(|pin| format!("  {}: recorded {}, checked out {}", pin.path, short(&pin.recorded), short(&pin.head))).collect();
    (!lines.is_empty()).then(|| {
        [
            "",
            "A submodule pin this session moved is not committed (KIT-T2373):",
            &lines.join("\n"),
            "Commit the pin with its ticket before the session ends; left moved, the next writer's push is refused.",
            "Work another session reconciles right now: say so in the closing reply and stop again.",
        ]
        .join("\n")
    })
}
