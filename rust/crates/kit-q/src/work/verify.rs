//! `q verify [scope]`: whether the database holds what the store files say now, told by their times and sizes. It reads
//! nothing in, so it tells how far behind the database was.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use kit_base::local_path::LocalPath;
use kit_store::cache::db_path;
use kit_store::cache::fill::stores;
use kit_store::cache::select::Record;
use kit_store::command::{Answer, FAILED};
use kit_store::tickets::id_utils::{read_id_config, stat_store_files};
use serde_json::{json, to_string_pretty, Value};

use super::{text_of, Asked};
use crate::ctx::{exists, join};
use crate::Stop;

const NEVER_FILLED: &str = "q verify: no DB found — cache has never been hydrated.\n";

/// How the database and the files of one store differ.
struct Compared {
    scope: String,
    ai_dir: String,
    added: Vec<String>,
    changed: Vec<String>,
    removed: Vec<String>,
}

impl Compared {
    fn of(asked: &Asked, ai_dir: String) -> Result<Compared, Stop> {
        let scope = read_id_config(Path::new(&ai_dir)).key;
        let files = stat_store_files(Path::new(&ai_dir));
        let held = asked.select("SELECT relpath, mtime, size FROM source_files WHERE scope = ?", &[&scope])?;
        let (mut added, mut changed) = (Vec::new(), Vec::new());
        let by_path: HashMap<&str, &Record> = held.iter().map(|row| (text_of(row, "relpath"), row)).collect();
        for file in &files {
            let Some(row) = by_path.get(file.rel_path.as_str()) else {
                added.push(file.rel_path.clone());
                continue;
            };
            if row["mtime"].as_f64() != Some(file.mtime_ms) || row["size"].as_u64() != Some(file.size) {
                changed.push(file.rel_path.clone());
            }
        }
        let there: HashSet<&str> = files.iter().map(|file| file.rel_path.as_str()).collect();
        let removed = held.iter().map(|row| text_of(row, "relpath")).filter(|path| !there.contains(path)).map(str::to_string).collect();
        Ok(Compared { scope, ai_dir, added, changed, removed })
    }

    fn is_stale(&self) -> bool {
        !(self.added.is_empty() && self.changed.is_empty() && self.removed.is_empty())
    }

    fn status(&self) -> &'static str {
        if self.is_stale() { "stale" } else { "fresh" }
    }

    fn json(&self) -> Value {
        json!({ "scope": self.scope, "aiDir": self.ai_dir, "status": self.status(), "delta": { "added": self.added, "changed": self.changed, "removed": self.removed } })
    }

    fn text(&self) -> String {
        let kinds = [('+', "added", &self.added), ('~', "changed", &self.changed), ('-', "removed", &self.removed)];
        let counts: Vec<String> = kinds.iter().filter(|(_, _, files)| !files.is_empty()).map(|(mark, name, files)| format!("{mark}{} {name}", files.len())).collect();
        let evidence = if counts.is_empty() { String::new() } else { format!("  [{}]", counts.join(", ")) };
        let files: String = kinds.iter().flat_map(|(mark, _, files)| files.iter().map(move |file| format!("  {mark} {file}\n"))).collect();
        format!("{}  {}{evidence}\n{files}", self.scope, self.status())
    }
}

/// Fails when any store is behind, the ones not shown among them.
pub fn verify(asked: &Asked, forced_root: Option<&LocalPath>, json: bool) -> Result<Answer, Stop> {
    if !exists(&db_path(&asked.ctx.env)) {
        return Ok(Answer { stdout: NEVER_FILLED.to_string(), code: FAILED, ..Answer::default() });
    }
    let dirs = forced_root.map_or_else(|| stores(&asked.ctx.env, &asked.ctx.kit_root), |root| vec![join(&[root.as_str(), ".ai"])]);
    let compared = dirs.into_iter().map(|dir| Compared::of(asked, dir)).collect::<Result<Vec<_>, _>>()?;
    let scope = asked.scope(asked.args.first().map(String::as_str));
    let shown: Vec<&Compared> = compared.iter().filter(|one| scope.is_empty() || one.scope == scope).collect();
    let stdout = if json {
        format!("{}\n", to_string_pretty(&shown.iter().map(|one| one.json()).collect::<Vec<_>>()).unwrap_or_default())
    } else {
        shown.iter().map(|one| one.text()).collect()
    };
    Ok(Answer { stdout, code: if compared.iter().any(Compared::is_stale) { FAILED } else { 0 }, ..Answer::default() })
}
