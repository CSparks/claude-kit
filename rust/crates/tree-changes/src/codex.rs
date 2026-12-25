//! Whether a Codex session worked in a repo lately. Codex writes files outside these hooks, so nothing else shows it.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use kit_base::Env;
use kit_store::tickets::js_text::date_parse;

/// A session is logged under the day it began.
const DAYS_READ: usize = 2;
const PART_BYTES: u64 = 1 << 16;
const STAMP: &str = "{\"timestamp\":\"";

/// The entries of `dir`, latest name first.
fn latest(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    found.sort_by(|a, b| b.cmp(a));
    found
}

fn part(file: &mut File, from: SeekFrom) -> String {
    let mut bytes = Vec::new();
    let _ = file.seek(from).and_then(|_| file.take(PART_BYTES).read_to_end(&mut bytes));
    String::from_utf8_lossy(&bytes).into_owned()
}

/// True when the log's first rows name `root` and its last row is of `since_ms` or later. A log's file time does not
/// follow its rows.
fn wrote_since(log: &Path, root: &str, since_ms: i64) -> bool {
    let Ok(mut file) = File::open(log) else { return false };
    let size = file.metadata().map_or(0, |meta| meta.len());
    let tail = part(&mut file, SeekFrom::Start(size.saturating_sub(PART_BYTES)));
    let last = tail.rfind(STAMP).and_then(|at| tail[at + STAMP.len()..].split('"').next()).and_then(date_parse);
    last.is_some_and(|at| at as i64 >= since_ms) && names(&part(&mut file, SeekFrom::Start(0)).replace("\\\\", "/").to_lowercase(), &root.to_lowercase())
}

/// True when `text` holds the folder `root` or a path in it, and not only another folder whose name starts the same.
fn names(text: &str, root: &str) -> bool {
    let ends = |rest: &str| !rest.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'));
    text.match_indices(root).any(|(at, _)| ends(&text[at + root.len()..]))
}

pub(crate) fn worked_in(root: &str, since_ms: i64, env: &Env) -> bool {
    let home = env.non_empty("CODEX_HOME").map_or_else(|| Path::new(&env.home_dir()).join(".codex"), PathBuf::from);
    let years = latest(&home.join("sessions"));
    let days = years.iter().flat_map(|year| latest(year)).flat_map(|month| latest(&month)).take(DAYS_READ);
    days.flat_map(|day| latest(&day)).any(|log| wrote_since(&log, root, since_ms))
}
