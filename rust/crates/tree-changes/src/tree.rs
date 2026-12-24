//! Listings of files with their size and time, read from the folders in this process.

use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;

use ignore::WalkBuilder;

/// Size and time of last change.
pub type Stamp = (u64, SystemTime);
/// Repo-relative path with `/` to its stamp.
pub type Tree = HashMap<String, Stamp>;

const STORE: &str = ".ai";
/// The parts of the work store that change through its verbs only.
const STORE_PARTS: &[&str] = &[
    "tickets", "decisions", "questions", "notes", "epics", "requests", "inbox", "resolved", "reminders", "red-by-design",
    "SESSION.md", "agents.jsonl", "uat-handoffs.jsonl", "read-receipts.json", "REGRESSIONS.md", "SUPERSEDED.md",
];

fn collect(builder: &WalkBuilder, root: &Path, into: &mut Tree) {
    for entry in builder.build().flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        let (Ok(rel), Ok(changed)) = (entry.path().strip_prefix(root), meta.modified()) else { continue };
        if !meta.is_dir() {
            into.insert(rel.to_string_lossy().replace('\\', "/"), (meta.len(), changed));
        }
    }
}

/// Every file git would not ignore, without the work store and without nested repos.
pub fn files(root: &str) -> Tree {
    let root = Path::new(root);
    let mut builder = WalkBuilder::new(root);
    builder.hidden(false).ignore(false).parents(false).filter_entry(|entry| {
        let name = entry.file_name();
        let top = entry.depth() == 1;
        let folder = entry.file_type().is_some_and(|kind| kind.is_dir());
        name != ".git" && !(top && name == STORE) && (entry.depth() == 0 || !folder || !entry.path().join(".git").exists())
    });
    let mut found = Tree::new();
    collect(&builder, root, &mut found);
    found
}

/// The guarded files of the work store, which may lie in another repo behind a link.
pub fn store_files(root: &str) -> Tree {
    let root = Path::new(root);
    let mut found = Tree::new();
    for part in STORE_PARTS {
        let path = root.join(STORE).join(part);
        if path.exists() {
            collect(WalkBuilder::new(path).standard_filters(false), root, &mut found);
        }
    }
    found
}
