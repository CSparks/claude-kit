//! Who sent a `builds` call that named no writer (KIT-D232): one file a call, which `builds` reads to name the run
//! (scripts/broker/writer-notes.mjs).

use std::path::PathBuf;

use hook_core::Call;
use kit_base::runtime_path::runtime_root;
use serde_json::json;

const FOLDER: &str = "writer-notes";
const KEPT_MS: i64 = 24 * 60 * 60 * 1000;

fn folder(call: &Call) -> PathBuf {
    PathBuf::from(runtime_root(&call.env)).join(FOLDER)
}

/// The time a note's file name starts with.
fn written_at(name: &str) -> Option<i64> {
    name.split('-').next()?.parse().ok()
}

fn prune(call: &Call, folder: &std::path::Path) {
    let old = |name: &str| written_at(name).is_some_and(|at| call.clock.now_ms - at > KEPT_MS);
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_name().to_str().is_some_and(old) {
            // Another call may have pruned it first.
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Keeps `command` under `writer` (`session|agent`, safe characters only).
pub fn record(call: &Call, writer: &str, command: &str) -> std::io::Result<()> {
    let folder = folder(call);
    std::fs::create_dir_all(&folder)?;
    prune(call, &folder);
    let name = format!("{}-{}.json", call.clock.now_ms, writer.replace('|', "-"));
    std::fs::write(folder.join(name), json!({ "writer": writer, "command": command }).to_string())
}
