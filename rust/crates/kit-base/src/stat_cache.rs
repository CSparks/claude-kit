//! Memoizes a per-file computation across processes, keyed on modification time and size. The cache files are shared
//! with the JavaScript. An unreadable cache means every file is computed again.

use std::fs;
use std::time::UNIX_EPOCH;

use serde_json::{Map, Value};
use sha1::{Digest, Sha1};

use crate::env::Env;
use crate::jspath::{self, Style};
use crate::jstext;

#[derive(Clone, Debug, PartialEq)]
pub struct FileStat {
    pub path: String,
    pub name: String,
    pub mtime_ms: f64,
    pub size: u64,
}

/// `$CLAUDE_KIT_CACHE_DIR`, else `<plugin root>/.cache`, the plugin root being `kit_root` when none is named.
pub fn cache_dir(env: &Env, kit_root: &str) -> String {
    if let Some(dir) = env.non_empty("CLAUDE_KIT_CACHE_DIR") {
        return dir.to_string();
    }
    jspath::join(Style::native(), &[env.non_empty("CLAUDE_PLUGIN_ROOT").unwrap_or(kit_root), ".cache"])
}

/// A short stable hash of a path, for naming a per-root cache file.
pub fn path_key(path: &str) -> String {
    let digest = Sha1::digest(jspath::slashed(path).to_lowercase().as_bytes());
    digest.iter().take(6).map(|byte| format!("{byte:02x}")).collect()
}

/// `stats.mtimeMs` as Node computes it.
pub fn mtime_ms(meta: &fs::Metadata) -> f64 {
    let Ok(modified) = meta.modified() else { return 0.0 };
    match modified.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_secs() as f64 * 1e3 + f64::from(after.subsec_nanos()) / 1e6,
        Err(before) => -(before.duration().as_secs_f64() * 1e3),
    }
}

fn read_cache(file: &str) -> Map<String, Value> {
    fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|value| match value {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default()
}

fn write_cache(file: &str, data: Map<String, Value>) {
    let temp = format!("{file}.{}.tmp", std::process::id());
    let written = fs::create_dir_all(jspath::dirname(Style::native(), file))
        .and_then(|()| fs::write(&temp, jstext::to_json(&Value::Object(data))))
        .and_then(|()| fs::rename(&temp, file));
    let _ = written;
}

/// One value per file, in order; only changed files are computed. A null is no value: its file is computed again.
pub fn stat_cached(dir: &str, name: &str, files: &[FileStat], compute: impl FnMut(&str) -> Value) -> Vec<Value> {
    stat_cached_within(usize::MAX, dir, name, files, compute).unwrap_or_default()
}

/// [`stat_cached`], or `None` with nothing computed when more than `most` files would have to be.
pub fn stat_cached_within(most: usize, dir: &str, name: &str, files: &[FileStat], mut compute: impl FnMut(&str) -> Value) -> Option<Vec<Value>> {
    let file = jspath::join(Style::native(), &[dir, &format!("{name}.json")]);
    let cached = read_cache(&file);
    let kept = |stat: &FileStat| {
        cached.get(&stat.path).filter(|hit| {
            hit.get("m").and_then(Value::as_f64) == Some(stat.mtime_ms)
                && hit.get("s").and_then(Value::as_u64) == Some(stat.size)
                && hit.get("v").is_some_and(|value| !value.is_null())
        })
    };
    if files.iter().filter(|stat| kept(stat).is_none()).count() > most {
        return None;
    }
    let mut next = Map::new();
    let mut dirty = cached.len() != files.len();
    let values = files
        .iter()
        .map(|stat| {
            let entry = match kept(stat) {
                Some(hit) => hit.clone(),
                None => {
                    dirty = true;
                    let mut entry = Map::new();
                    entry.insert("m".to_string(), Value::from(stat.mtime_ms));
                    entry.insert("s".to_string(), Value::from(stat.size));
                    entry.insert("v".to_string(), compute(&stat.path));
                    Value::Object(entry)
                }
            };
            let value = entry.get("v").cloned().unwrap_or(Value::Null);
            next.insert(stat.path.clone(), entry);
            value
        })
        .collect();
    if dirty {
        write_cache(&file, next);
    }
    Some(values)
}

/// Every `.md` directly under `dir` that `skip` does not name, without reading it. Empty when the folder is unreadable.
pub fn stat_markdown_files(dir: &str, skip: impl Fn(&str) -> bool) -> Vec<FileStat> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    // `readdirSync` gives the file system's order on Windows and byte order elsewhere.
    if !cfg!(windows) {
        names.sort();
    }
    names
        .into_iter()
        .filter(|name| name.ends_with(".md") && !skip(name))
        .filter_map(|name| {
            let path = jspath::join(Style::native(), &[dir, &name]);
            let meta = fs::metadata(&path).ok()?;
            Some(FileStat { mtime_ms: mtime_ms(&meta), size: meta.len(), path, name })
        })
        .collect()
}
