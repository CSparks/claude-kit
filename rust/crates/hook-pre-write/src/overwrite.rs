//! A Write over a tracked file the agent has not read since its context was compacted replaces text it no longer holds
//! (check-id `unread-overwrite`). No program starts: the git index and the transcript's tail are read as files.

use std::path::Path;

use hook_core::Call;
use kit_base::jspath::{self, Style};
use kit_store::frameworks::turn_writes::index_blobs;
use kit_store::transcript::unread_since_compaction;

/// The refusal, without its exclusion footer, when this call is such a Write of `abs`, which is `rel` in `root`.
pub(crate) fn refusal(call: &Call, file: &str, abs: &str, root: &str, rel: &str) -> Option<String> {
    if call.payload.text("tool_name") != "Write" || !Path::new(abs).is_file() {
        return None;
    }
    if !index_blobs(root, [rel])?.contains_key(rel) {
        return None;
    }
    let spelled = |path: &str| {
        let full = jspath::resolve(Style::native(), &call.cwd, &[path]).replace('\\', "/");
        if cfg!(windows) { full.to_lowercase() } else { full }
    };
    let wanted = spelled(abs);
    if !unread_since_compaction(&call.transcript(), &|read| spelled(read) == wanted).ok()? {
        return None;
    }
    // A file that does not open is still replaced by a Write.
    let lines = std::fs::read(abs).map_or_else(|_| "unknown".to_string(), |bytes| bytes.split_inclusive(|byte| *byte == b'\n').count().to_string());
    Some(format!(
        "\nBLOCKED: {file} is a tracked file of {lines} lines that you have not read since your context was compacted: Write would replace all of it.\n  Read it with the Read tool, then change it with Edit, or Write it whole.\n"
    ))
}
