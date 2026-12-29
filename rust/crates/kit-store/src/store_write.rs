//! Write-through item file (hooks/lib/store-write.mjs): write the file, then hydrate its store's cache.

use kit_base::jspath::{self, Style};
use kit_base::{paths, whole_write};

/// Hydrates the SQLite cache of one store root (scripts/hydrate-db.mjs, which stays outside this crate).
pub type Hydrate<'a> = &'a dyn Fn(&str) -> Result<(), String>;

/// Writes the item; returns the stderr line when only the hydrate failed. The write is never inside the hydrate guard.
pub fn write_item_file(abs_file: &str, content: &str, hydrate: Hydrate) -> std::io::Result<Option<String>> {
    whole_write::write(abs_file, content)?;
    let Some(root) = paths::store_root(&jspath::dirname(Style::native(), abs_file)) else {
        return Ok(None);
    };
    Ok(hydrate(&root).err().map(|e| format!("writeItemFile: hydrate failed for {abs_file} — cache may be stale ({e})\n")))
}
