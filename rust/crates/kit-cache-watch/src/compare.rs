//! The full comparison: every store file against what the database read. A folder's listing carries the size and time of
//! its files, so no file is opened, and queries go on meanwhile.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::cache::{held_files, Unavailable};
use kit_store::tickets::id_utils::is_item_path;

use super::sources::{stat, time_and_size, Sources, Stat};

/// The item files of a store by their path in it; `None` for a store folder that cannot be listed.
fn on_disk(dir: &str) -> Option<HashMap<String, Stat>> {
    let mut found = HashMap::new();
    let mut folders: Vec<String> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    folders.push("tickets/archive".to_string());
    for folder in folders.into_iter().filter(|name| is_item_path(&format!("{name}/a.md"))) {
        let at = jspath::join(Style::native(), &[dir, &folder]);
        // Not a folder, or gone since: the hydrate looks for each file itself before it drops what is held of it.
        let Ok(entries) = std::fs::read_dir(Path::new(&at)) else { continue };
        for entry in entries.flatten() {
            let relpath = format!("{folder}/{}", entry.file_name().to_string_lossy());
            if !is_item_path(&relpath) {
                continue;
            }
            // A link's own size and time say nothing of its file.
            let listed = entry.metadata().ok().and_then(|meta| time_and_size(&meta));
            if let Some(stat) = listed.or_else(|| stat(&entry.path().to_string_lossy())) {
                found.insert(relpath, stat);
            }
        }
    }
    Some(found)
}

/// The files that are new, changed or gone since the database read them.
pub fn behind(env: &Env, sources: &Sources) -> Result<BTreeSet<String>, Unavailable> {
    let mut by_scope: HashMap<&str, Vec<&str>> = HashMap::new();
    for (dir, scope) in sources.stores() {
        by_scope.entry(scope).or_default().push(dir);
    }
    let mut out = BTreeSet::new();
    for (scope, dirs) in by_scope {
        let held = held_files(env, scope)?;
        let listed: Vec<_> = dirs.iter().map(|dir| (*dir, on_disk(dir))).collect();
        let full = |dir: &str, relpath: &str| jspath::join(Style::native(), &[dir, relpath]);
        for (dir, files) in &listed {
            let changed = files.iter().flatten().filter(|(relpath, stat)| held.get(*relpath) != Some(stat));
            out.extend(changed.map(|(relpath, _)| full(dir, relpath)));
        }
        if listed.iter().all(|(_, files)| files.is_some()) {
            let is_gone = |relpath: &&String| !listed.iter().any(|(_, files)| files.as_ref().is_some_and(|f| f.contains_key(*relpath)));
            out.extend(held.keys().filter(is_gone).flat_map(|relpath| dirs.iter().map(|dir| full(dir, relpath))));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `CLAUDE_KIT_DB=<a copy of the database>`, on this crate's `a_comparison_of_this_machines_stores -- --ignored --nocapture`.
    #[test]
    #[ignore = "a timing: lists this machine's stores"]
    fn a_comparison_of_this_machines_stores() {
        let env = Env::from_process();
        let sources = Sources::load(&env, concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."), &Sources::default());
        for round in ["first", "second"] {
            let started = std::time::Instant::now();
            let behind = behind(&env, &sources).expect("a database");
            println!("{round}: {:.0} ms, {} files differ", started.elapsed().as_secs_f64() * 1e3, behind.len());
        }
    }
}
