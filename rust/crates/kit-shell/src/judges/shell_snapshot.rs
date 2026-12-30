//! The content hash of a file as the shell-call records hold it (hooks/lib/shell-snapshot.mjs).

use kit_base::jspath::{join, Style};
use kit_base::local_files;
use kit_store::tool_writes::hash_of;

const HASH_MAX_BYTES: u64 = 1 << 20;

/// The content hash of `rel` as it sits on disk now, empty when it is missing or too large to hash.
pub fn content_hash_of(root: &str, rel: &str) -> String {
    let path = join(Style::native(), &[root, rel]);
    match local_files::metadata(&path) {
        Ok(meta) if meta.len() <= HASH_MAX_BYTES => local_files::read(&path).map_or_else(|_| String::new(), |b| hash_of(&b)),
        _ => String::new(),
    }
}
