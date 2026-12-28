//! The alignment of a workspace that is no git checkout, an archive's extract or a copied folder
//! (scripts/broker/extract-align.mjs). An archive keeps the times of its commit, older than what another tree built into the
//! same target folder, so its files are compared by content.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::SystemTime;

use kit_base::jstext::number_text;
use kit_base::stat_cache::mtime_ms;
use kit_store::tool_writes::hash_of;
use regex::Regex;
use serde_json::{Map, Value};

use crate::align::{content_dir, last_kind, read_json, set_last_kind, touch, write_json, Kind};
use crate::command::folders_above;

const SOURCES: [&str; 10] = ["rs", "toml", "wgsl", "glsl", "frag", "vert", "ron", "json", "md", "txt"];
const SKIPPED: [&str; 5] = ["target", ".git", "node_modules", ".ai", "dist"];
/// A larger file is told apart by its size and time.
const MAX_HASHED_BYTES: u64 = 4 << 20;
const MAX_FILES: usize = 200_000;

static WORKSPACE_TABLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*\[workspace[\].]").expect("fixed pattern"));

/// The nearest folder at or above `cwd` whose manifest has a workspace table, else the nearest with a manifest.
fn workspace_root(cwd: &str) -> Option<String> {
    let folders: Vec<String> = folders_above(cwd).into_iter().filter(|dir| Path::new(dir).join("Cargo.toml").exists()).collect();
    let is_workspace = |dir: &&String| std::fs::read_to_string(Path::new(dir).join("Cargo.toml")).is_ok_and(|text| WORKSPACE_TABLE.is_match(&text));
    folders.iter().find(is_workspace).or(folders.first()).cloned()
}

fn is_source(name: &str) -> bool {
    SOURCES.contains(&name.rsplit('.').next().unwrap_or("").to_lowercase().as_str())
}

/// Every source file under `root` with the hash of its content.
fn hash_sources(root: &Path) -> Map<String, Value> {
    let mut found = Map::new();
    let mut open: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(dir) = open.pop().filter(|_| found.len() < MAX_FILES) {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let (name, path) = (entry.file_name().to_string_lossy().into_owned(), entry.path());
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() && !SKIPPED.contains(&name.as_str()) {
                open.push(path);
            } else if kind.is_file() && is_source(&name) {
                let Ok(meta) = entry.metadata() else { continue };
                let hash = if meta.len() > MAX_HASHED_BYTES {
                    Some(format!("{}:{}", meta.len(), number_text(mtime_ms(&meta))))
                } else {
                    std::fs::read(&path).ok().map(|bytes| hash_of(&bytes))
                };
                if let (Some(hash), Ok(within)) = (hash, path.strip_prefix(root)) {
                    found.insert(within.to_string_lossy().replace('\\', "/"), hash.into());
                }
            }
        }
    }
    found
}

/// Gives every changed file a new time, all of them when a checkout built last; the number of files.
pub fn align_extract(cwd: &str, target_dir: &str) -> io::Result<usize> {
    let Some(root) = workspace_root(cwd).filter(|_| !target_dir.is_empty()) else { return Ok(0) };
    let root = Path::new(&root);
    let ledger = content_dir(target_dir).join("extract.json");
    let now = hash_sources(root);
    let last = last_kind(target_dir);
    let known = if last == Some(Kind::Extract) { read_json(&ledger) } else { None };
    let when = SystemTime::now();
    let is_changed = |path: &str, hash: &Value| known.as_ref().is_none_or(|known| known.get(path) != Some(hash));
    let touched = if last.is_none() { 0 } else { now.iter().filter(|(path, hash)| is_changed(path, hash) && touch(&root.join(path), when)).count() };
    write_json(&ledger, &Value::Object(now))?;
    set_last_kind(target_dir, Kind::Extract)?;
    Ok(touched)
}
