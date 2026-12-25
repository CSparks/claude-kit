//! What changes when a file of the project's store does. The items come from the database; the few files it holds no item
//! for are listed: those beside the stores, and those of the folders that hold no items (`reminders`, `red-by-design`).

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;

use hook_core::Call;
use hook_reply_rules::stop::or_empty;
use kit_store::cache::{project_items, Query, Unavailable};
use kit_store::tickets::id_utils::STORE_TYPE;

fn holds_items(folder: &str) -> bool {
    folder == "inbox" || STORE_TYPE.iter().any(|(store, _)| *store == folder)
}

/// Each entry's name, time and size; of a folder its time, which moves when a file is added, renamed or removed.
fn hash_entries(dir: &Path, deeper: bool, into: &mut DefaultHasher) {
    let Ok(listed) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = listed
        .flatten()
        .filter_map(|entry| {
            let mut meta = entry.metadata().ok()?;
            if meta.is_dir() {
                // Windows lists a folder with the time it had before its last change until somebody opens it.
                meta = fs::metadata(entry.path()).ok()?;
            }
            let size = if meta.is_dir() { None } else { Some(meta.len()) };
            Some((entry.file_name().to_string_lossy().into_owned(), meta.modified().ok(), size))
        })
        // A dotted file is the session's own (`.session`), which git ignores.
        .filter(|(name, _, size)| size.is_none() || !name.starts_with('.'))
        .collect();
    entries.sort();
    entries.hash(into);
    for (name, _, size) in entries {
        if deeper && size.is_none() && !name.starts_with('.') && !holds_items(&name) {
            hash_entries(&dir.join(name), false, into);
        }
    }
}

pub fn of(call: &Call, root: &str) -> Result<String, Unavailable> {
    let items = or_empty(&call.env, root, project_items(&call.env, root, Query::default()))?;
    let mut all = DefaultHasher::new();
    for (item, _) in &items {
        (&item.file, item.mtime_ms.to_bits()).hash(&mut all);
    }
    hash_entries(&Path::new(root).join(".ai"), true, &mut all);
    Ok(format!("{:016x}", all.finish()))
}
