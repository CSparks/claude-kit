//! The index file: its schema, and the refresh that brings it level with the tree.

use std::collections::{HashMap, HashSet};
use std::fs::{self, FileTimes};
use std::time::{Duration, SystemTime};

use kit_base::jspath;
use kit_base::Env;
use kit_store::dispatch::code_index_extract::classify_stamp;
use rusqlite::{params, Connection, ErrorCode, OptionalExtension};
use serde_json::Value;

use super::extract::{symbols, Symbol};
use super::source::{self, File, Root};
use super::{parallel, Index};
use crate::ctx::{dirname, join};

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
/// How many files are held in memory while a large change is written.
const READ_AT_ONCE: usize = 512;
const TRIGRAMS_HELD_BY_DEFAULT: i64 = 1 << 20;
/// How many bytes of trigrams a large change gathers before it writes them; the default merges them again and again.
const TRIGRAMS_HELD: i64 = 64 << 20;
/// The page cache, in KiB, holds the trigram pages a large change writes over and over.
const SCHEMA: &str = "
PRAGMA journal_size_limit = 4194304;
PRAGMA cache_size = -65536;
CREATE TABLE IF NOT EXISTS files (
  id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, kind TEXT NOT NULL, lang TEXT NOT NULL,
  mtime REAL NOT NULL, size INTEGER NOT NULL, lines INTEGER NOT NULL);
CREATE VIRTUAL TABLE IF NOT EXISTS content USING fts5(body, tokenize='trigram');
CREATE TABLE IF NOT EXISTS symbols (file_id INTEGER NOT NULL, name TEXT NOT NULL, type TEXT NOT NULL, line INTEGER NOT NULL, scope TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS symbols_name ON symbols(name COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS symbols_file ON symbols(file_id);
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
";
/// Readers never wait on a writer under a write-ahead log, and an index that can be built again need not wait for the disk.
const LOGGING: &str = "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL";

const STATES_KEY: &str = "git";
const STAMP_KEY: &str = "classify";
const ROOT_KEY: &str = "root";
/// The rule for scratch folders as the JavaScript writes it: an index with another stamp is listed whole again.
const SCRATCH_STAMP: &str = r"^(?:(?!src\/)[^/]+\/)*(?:target|node_modules|dist|build|out|coverage|__pycache__|\.cache)\/";

fn stamp() -> String {
    format!("{};{SCRATCH_STAMP}", classify_stamp())
}

fn is_held(error: &rusqlite::Error) -> bool {
    matches!(error.sqlite_error_code(), Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked))
}

fn open(path: &str) -> rusqlite::Result<Connection> {
    let db = Connection::open(path)?;
    db.busy_timeout(BUSY_TIMEOUT)?;
    db.execute_batch(SCHEMA)?;
    match db.execute_batch(LOGGING) {
        Err(error) if !is_held(&error) => Err(error),
        _ => Ok(db),
    }
}

/// The file's time is its last use, which the upkeep of the index folder reads.
fn mark_used(path: &str) {
    let now = SystemTime::now();
    let marked = fs::File::options().append(true).open(path).and_then(|file| file.set_times(FileTimes::new().set_accessed(now).set_modified(now)));
    // An index not marked is only listed as idle.
    let _ = marked;
}

fn meta(db: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    db.query_row("SELECT value FROM meta WHERE key = ?", [key], |row| row.get(0)).optional()
}

/// What the index holds of one file.
struct Known {
    kind: String,
    lang: String,
    mtime: f64,
    size: u64,
}

fn known_files(db: &Connection) -> rusqlite::Result<HashMap<String, Known>> {
    let mut query = db.prepare("SELECT path, kind, lang, mtime, size FROM files")?;
    let rows = query.query_map([], |row| Ok((row.get(0)?, Known { kind: row.get(1)?, lang: row.get(2)?, mtime: row.get(3)?, size: row.get(4)? })))?;
    rows.collect()
}

#[derive(Default)]
struct Plan {
    stale: Vec<File>,
    gone: Vec<String>,
}

fn differs(known: Option<&Known>, file: &File) -> bool {
    known.is_none_or(|known| known.mtime != file.mtime || known.size != file.size)
}

fn full_plan(known: &HashMap<String, Known>, files: Vec<File>) -> Plan {
    let listed: HashSet<&str> = files.iter().map(|file| file.rel.as_str()).collect();
    let gone = known.keys().filter(|path| !listed.contains(path.as_str())).cloned().collect();
    Plan { stale: files.into_iter().filter(|file| differs(known.get(&file.rel), file)).collect(), gone }
}

/// Looks only at what git says moved, and at the work-store files, which git may not track.
fn changes_plan(known: &HashMap<String, Known>, root: &str, roots: &[Root], mut paths: HashSet<String>, tickets: bool) -> Plan {
    let items: HashSet<String> = if tickets { roots.iter().flat_map(source::store_items).collect() } else { HashSet::new() };
    paths.extend(items.iter().cloned());
    paths.extend(roots.iter().flat_map(source::store_files));
    let mut plan = Plan::default();
    if tickets {
        let is_dropped = |path: &&String| known[*path].kind == "ticket" && !items.contains(*path) && !paths.contains(*path);
        plan.gone = known.keys().filter(is_dropped).cloned().collect();
    }
    let paths: Vec<String> = paths.into_iter().collect();
    let now = parallel::map(&paths, |path| source::describe(root, path));
    for (path, file) in paths.into_iter().zip(now) {
        let row = known.get(&path);
        match file {
            Some(file) if differs(row, &file) => plan.stale.push(file),
            None if row.is_some() => plan.gone.push(path),
            _ => {}
        }
    }
    plan
}

/// Drops whatever row holds `path` now: another run may have written it since the plan was made.
fn drop_path(db: &Connection, path: &str) -> rusqlite::Result<()> {
    let id: Option<i64> = db.query_row("SELECT id FROM files WHERE path = ?", [path], |row| row.get(0)).optional()?;
    let Some(id) = id else { return Ok(()) };
    for statement in ["DELETE FROM content WHERE rowid = ?", "DELETE FROM symbols WHERE file_id = ?", "DELETE FROM files WHERE id = ?"] {
        db.prepare_cached(statement)?.execute([id])?;
    }
    Ok(())
}

/// A file's text and symbols, `None` for one that cannot be read or is no text.
fn read(file: &File) -> Option<(String, Vec<Symbol>)> {
    let bytes = fs::read(&file.abs).ok().filter(|bytes| source::is_text(bytes))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let symbols = symbols(&file.lang, &text, &file.rel);
    Some((text, symbols))
}

fn insert(db: &Connection, file: &File, text: &str, symbols: Vec<Symbol>) -> rusqlite::Result<()> {
    let lines = text.split('\n').count();
    db.prepare_cached("INSERT INTO files (path, kind, lang, mtime, size, lines) VALUES (?, ?, ?, ?, ?, ?)")?
        .execute(params![file.rel, file.kind, file.lang, file.mtime, file.size, lines])?;
    let id = db.last_insert_rowid();
    db.prepare_cached("INSERT INTO content (rowid, body) VALUES (?, ?)")?.execute(params![id, text])?;
    let mut add = db.prepare_cached("INSERT INTO symbols VALUES (?, ?, ?, ?, ?)")?;
    for symbol in symbols {
        add.execute(params![id, symbol.name, symbol.kind, symbol.line, symbol.scope])?;
    }
    Ok(())
}

/// Writes the plan in one transaction that holds the write lock throughout. True when it changed a file's row.
fn apply(db: &Connection, plan: &Plan, states: Option<&str>, root: &str) -> rusqlite::Result<bool> {
    let write = || -> rusqlite::Result<bool> {
        for path in &plan.gone {
            drop_path(db, path)?;
        }
        let mut changed = !plan.gone.is_empty();
        let hold = |bytes: i64| db.execute("INSERT INTO content(content, rank) VALUES('hashsize', ?)", [bytes]);
        let is_large = plan.stale.len() > READ_AT_ONCE;
        if is_large {
            hold(TRIGRAMS_HELD)?;
        }
        for part in plan.stale.chunks(READ_AT_ONCE) {
            for (file, read) in part.iter().zip(parallel::map(part, read)) {
                let Some((text, symbols)) = read else { continue };
                drop_path(db, &file.rel)?;
                insert(db, file, &text, symbols)?;
                changed = true;
            }
        }
        if is_large {
            // The size is a setting of the index file, which other programs write too.
            hold(TRIGRAMS_HELD_BY_DEFAULT)?;
        }
        let set = |key: &str, value: &str| db.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?, ?)", [key, value]);
        if let Some(states) = states {
            set(STATES_KEY, states)?;
        }
        set(STAMP_KEY, &stamp())?;
        set(ROOT_KEY, &jspath::realpath(root).unwrap_or_else(|| root.to_string()))?;
        Ok(changed)
    };
    db.execute_batch("BEGIN IMMEDIATE")?;
    let done = write().and_then(|changed| db.execute_batch("COMMIT").map(|()| changed));
    if done.is_err() {
        // The first error is the one to report.
        let _ = db.execute_batch("ROLLBACK");
    }
    done
}

fn files_of(known: HashMap<String, Known>, root: &str) -> Vec<File> {
    let file = |(rel, known): (String, Known)| File { abs: join(&[root, &rel]), rel, kind: known.kind, lang: known.lang, mtime: known.mtime, size: known.size };
    known.into_iter().map(file).collect()
}

/// Brings the index at `path` level with the tree. One held by another writer past the timeout answers as it stands.
pub fn refresh(path: &str, root: &str, roots: &[Root], tickets: bool, env: &Env) -> Result<Index, String> {
    let failed = |error: rusqlite::Error| error.to_string();
    fs::create_dir_all(dirname(path)).map_err(|error| error.to_string())?;
    let db = open(path).map_err(failed)?;
    mark_used(path);
    let states = source::states(roots, env);
    let states_text = states.as_deref().map(|states| source::states_json(states).to_string());
    let is_stamped = meta(&db, STAMP_KEY).map_err(failed)?.as_deref() == Some(&stamp());
    let before = if is_stamped { meta(&db, STATES_KEY).map_err(failed)? } else { None };
    let known = known_files(&db).map_err(failed)?;
    let moved = states.as_ref().zip(before.as_ref()).and_then(|(now, before)| {
        let before: Value = serde_json::from_str(before).ok()?;
        source::changed(roots, &source::states_from(&before), now, env)
    });
    let plan = match moved {
        Some(paths) => changes_plan(&known, root, roots, paths, tickets),
        None => full_plan(&known, source::list(root, roots, env)),
    };
    let is_level = plan.stale.is_empty() && plan.gone.is_empty() && before.is_some() && before == states_text;
    let (changed, busy) = match is_level {
        true => (false, false),
        false => match apply(&db, &plan, states_text.as_deref(), root) {
            Ok(changed) => (changed, false),
            Err(error) if is_held(&error) => (false, true),
            Err(error) => return Err(failed(error)),
        },
    };
    let known = if changed { known_files(&db).map_err(failed)? } else { known };
    Ok(Index { files: files_of(known, root), db: Some(db), busy })
}
