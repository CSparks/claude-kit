//! The staleness test of `hydrate({ ifStale: true })` (scripts/hydrate-db.mjs): the cache is current when no markdown
//! file of any store is newer than it. `true` is given only when that was proven; every doubt is `false`, and the
//! JavaScript then decides. The stores looked at are never fewer than the script's (it also drops temp-folder stores
//! that claim a live key), so a `true` here is a `true` there.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::SystemTime;

use hook_core::Call;
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::runtime_path::is_sealed_runtime;
use kit_store::registry::{project_ai_dirs, read_registry, registry_path};

const DB_ENV: &str = "CLAUDE_KIT_DB";
const PLUGIN_ENV: &str = "CLAUDE_PLUGIN_ROOT";

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// `defaultDbPath()`.
fn db_path(call: &Call) -> String {
    match call.env.non_empty(DB_ENV) {
        Some(path) => path.to_string(),
        None => join(&[call.env.non_empty(PLUGIN_ENV).unwrap_or(&call.kit_root), ".cache", "workflow.db"]),
    }
}

/// The store folders the script hydrates.
fn sources(call: &Call) -> Vec<String> {
    let kit = (!is_sealed_runtime(&call.kit_root, &call.cwd, &call.env)).then(|| join(&[&call.kit_root, ".ai"]));
    let registry = read_registry(&registry_path(&call.env));
    kit.into_iter().chain(project_ai_dirs(&registry).into_iter().map(|(_, dir)| dir)).collect()
}

pub(crate) fn is_current(call: &Call) -> bool {
    let db = db_path(call);
    if !is_local(&db, Style::native()) {
        return false;
    }
    let Ok(built) = fs::metadata(&db).and_then(|meta| meta.modified()) else { return false };
    sources(call).iter().all(|dir| is_local(dir, Style::native()) && !has_newer(call, Path::new(dir), built))
}

/// True when a markdown file below `dir` is newer than `built`, or that could not be told. A folder that cannot be
/// listed holds nothing, as in the script; links are not followed into.
fn has_newer(call: &Call, dir: &Path, built: SystemTime) -> bool {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => return !matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::PermissionDenied),
    };
    for entry in entries {
        if call.time_is_up() {
            return true;
        }
        let Ok(entry) = entry else { return true };
        let Ok(kind) = entry.file_type() else { return true };
        let newer = if kind.is_dir() {
            has_newer(call, &entry.path(), built)
        } else if entry.file_name().to_string_lossy().ends_with(".md") {
            // The listing already holds a plain file's time; only a link is opened, for the time of what it names.
            let meta = if kind.is_symlink() { fs::metadata(entry.path()) } else { entry.metadata() };
            meta.and_then(|meta| meta.modified()).map_or(true, |at| at > built)
        } else {
            false
        };
        if newer {
            return true;
        }
    }
    false
}
