//! Brings the work-item database level with the store files (scripts/hydrate-db.mjs, scripts/hydrate-fill.mjs). The files
//! are the source; nothing is ever written back to them. The JavaScript writes the same database with the same layout.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kit_base::jspath::{self, Style};
use kit_base::runtime_path::is_sealed_runtime;
use kit_base::Env;
use rusqlite::{Connection, ErrorCode, OptionalExtension, TransactionBehavior};

use super::schema::{SCHEMA, SCHEMA_VERSION};
use super::sync::{apply, has_work, plan_all, plan_files, plan_fronts};
use super::{db_path, refreshing};
use crate::js::{iso_string, number};
use crate::registry::{project_ai_dirs, read_registry, registry_path};
use crate::tickets::id_utils::read_id_config;

/// Left beside the database when a sync fails; the service's watcher answers it with a full comparison.
pub const FAILED_MARK: &str = "refresh-failed";
const LOCK_WAIT_ENV: &str = "CLAUDE_KIT_Q_LOCK_TIMEOUT_MS";
const LOCK_WAIT_MS: u64 = 10_000;
/// A group of files is one transaction of its own when frontmatter left out is read in, so another writer waits for one.
const FILES_AT_ONCE: usize = 100;

/// What to bring level. The default is every registered project's store in the machine's database.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wanted<'a> {
    /// This one project's store only.
    pub root: Option<&'a str>,
    /// These store files only; a database that has to be built is built whole.
    pub files: Option<&'a [String]>,
    /// Another database than the machine's.
    pub db: Option<&'a str>,
    /// Lets a project the registry does not name into the machine's database.
    pub allow_unregistered: bool,
    /// How long a write waits for another process's lock.
    pub lock_wait_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filled {
    Level { items: usize, reparsed: usize, deleted: usize, fresh: bool },
    /// The root is no registered project: its store would replace all rows of the project whose key it names.
    Unregistered,
}

#[derive(Debug)]
pub enum Failure {
    Locked,
    /// These store files are there and could not be read. All the others are in the database.
    Unread(Vec<String>),
    Other(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Locked => f.write_str("database is locked"),
            Failure::Unread(files) => write!(f, "could not read {}", files.join(", ")),
            Failure::Other(why) => f.write_str(why),
        }
    }
}

impl From<rusqlite::Error> for Failure {
    fn from(why: rusqlite::Error) -> Failure {
        match why.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Failure::Locked,
            _ => Failure::Other(why.to_string()),
        }
    }
}

/// How long work waits for another process's lock.
pub fn lock_wait_ms(env: &Env) -> u64 {
    let given = env.non_empty(LOCK_WAIT_ENV).map(number).filter(|ms| ms.is_finite() && *ms >= 0.0);
    given.map_or(LOCK_WAIT_MS, |ms| ms as u64)
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// One comparable form of a path: resolved, through every link, folded on Windows.
fn comparable(path: &str, cwd: &str) -> String {
    let full = jspath::resolve(Style::native(), cwd, &[path]);
    let real = jspath::realpath(&full).unwrap_or(full);
    if cfg!(windows) { real.to_lowercase() } else { real }
}

fn own_store(env: &Env, kit_root: &str) -> Option<String> {
    (!is_sealed_runtime(kit_root, kit_root, env)).then(|| join(&[kit_root, ".ai"]))
}

/// The store folders the database unites. A store in the temp folder does not take the key of one outside it.
pub fn stores(env: &Env, kit_root: &str) -> Vec<String> {
    let registry = read_registry(&registry_path(env));
    let named = project_ai_dirs(&registry).into_iter().map(|(_, dir)| dir);
    let mut dirs: Vec<String> = Vec::new();
    for dir in own_store(env, kit_root).into_iter().chain(named) {
        let full = jspath::resolve(Style::native(), kit_root, &[&dir]);
        if dirs.iter().all(|known| jspath::resolve(Style::native(), kit_root, &[known]) != full) {
            dirs.push(dir);
        }
    }
    let temp = comparable(&env.temp_dir(), kit_root);
    let claims: Vec<(String, bool)> =
        dirs.iter().map(|dir| (read_id_config(Path::new(dir)).key, comparable(dir, kit_root).starts_with(&temp))).collect();
    let is_kept = |at: usize| {
        let (key, in_temp) = &claims[at];
        key.is_empty() || !in_temp || !claims.iter().any(|(other, other_in_temp)| other == key && !other_in_temp)
    };
    dirs.into_iter().enumerate().filter(|(at, _)| is_kept(*at)).map(|(_, dir)| dir).collect()
}

/// True when the registry names the store of `root`, or it is the kit's own.
pub fn is_registered(env: &Env, kit_root: &str, root: &str) -> bool {
    let registry = read_registry(&registry_path(env));
    let mut known = own_store(env, kit_root).into_iter().chain(project_ai_dirs(&registry).into_iter().map(|(_, dir)| dir));
    let asked = [comparable(&join(&[root, ".ai"]), kit_root), comparable(root, kit_root)];
    known.any(|dir| asked.contains(&comparable(&dir, kit_root)))
}

/// Deletes the database with its side files, which would carry old pages into the next one.
fn discard(env: &Env, path: &str) -> Result<(), Failure> {
    let closed = (path == db_path(env)).then(|| refreshing(env));
    for side in ["", "-wal", "-shm"] {
        match fs::remove_file(format!("{path}{side}")) {
            Err(why) if why.kind() != std::io::ErrorKind::NotFound => return Err(Failure::Other(format!("{path}{side}: {why}"))),
            _ => {}
        }
    }
    drop(closed);
    Ok(())
}

fn version(db: &Connection) -> rusqlite::Result<Option<String>> {
    db.query_row("SELECT value FROM meta WHERE key = 'schema_version'", [], |row| row.get(0)).optional()
}

fn open(path: &str, lock_wait_ms: u64) -> rusqlite::Result<Connection> {
    let db = Connection::open(path)?;
    db.busy_timeout(Duration::from_millis(lock_wait_ms))?;
    Ok(db)
}

/// The database open for writing, and whether it has just been built. One of another version is built anew; a locked one
/// is unread, not outdated, and is left alone.
fn open_for_sync(env: &Env, path: &str, lock_wait_ms: u64) -> Result<(Connection, bool), Failure> {
    if let Some(folder) = Path::new(path).parent() {
        fs::create_dir_all(folder).map_err(|why| Failure::Other(format!("{}: {why}", folder.display())))?;
    }
    if Path::new(path).exists() {
        let db = open(path, lock_wait_ms)?;
        match version(&db).map_err(Failure::from) {
            Ok(Some(found)) if found == SCHEMA_VERSION => return Ok((db, false)),
            Err(Failure::Locked) => return Err(Failure::Locked),
            _ => drop(db),
        }
        discard(env, path)?;
    }
    let mut db = open(path, lock_wait_ms)?;
    db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
    let building = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let is_built: bool = building.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name = 'meta')", [], |row| row.get(0))?;
    if !is_built {
        building.execute_batch(SCHEMA)?;
        building.execute("INSERT INTO meta (key, value) VALUES ('schema_version', ?1)", [SCHEMA_VERSION])?;
    }
    building.commit()?;
    Ok((db, true))
}

fn count_items(db: &Connection) -> rusqlite::Result<usize> {
    db.query_row("SELECT COUNT(*) FROM items", [], |row| row.get::<_, i64>(0)).map(|n| usize::try_from(n).unwrap_or_default())
}

fn now_iso() -> String {
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis());
    iso_string(i64::try_from(ms).unwrap_or_default())
}

fn sync(env: &Env, kit_root: &str, path: &str, dirs: &[String], wanted: &Wanted) -> Result<Filled, Failure> {
    let (mut db, fresh) = open_for_sync(env, path, wanted.lock_wait_ms.unwrap_or_else(|| lock_wait_ms(env)))?;
    let plans = match wanted.files {
        Some(files) if !fresh => plan_files(&db, dirs, files, kit_root)?,
        _ => plan_all(&db, dirs)?,
    };
    // With nothing to write no write lock is taken.
    if !fresh && !has_work(&plans) {
        return Ok(Filled::Level { items: count_items(&db)?, reparsed: 0, deleted: 0, fresh });
    }
    let writing = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let counts = apply(&writing, &plans)?;
    let items = count_items(&writing)?;
    if fresh || counts.reparsed + counts.deleted > 0 {
        let sources: Vec<String> = dirs.iter().map(|dir| jspath::resolve(Style::native(), kit_root, &[dir])).collect();
        for (key, value) in [("hydrated_at", now_iso()), ("source_root", sources.join(";")), ("item_count", items.to_string())] {
            writing.execute("INSERT INTO meta (key, value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [key, &value])?;
        }
    }
    writing.commit()?;
    if !counts.unread.is_empty() {
        return Err(Failure::Unread(counts.unread));
    }
    Ok(Filled::Level { items, reparsed: counts.reparsed, deleted: counts.deleted, fresh })
}

fn is_damaged(why: &Failure) -> bool {
    matches!(why, Failure::Other(said) if ["malformed", "not a database"].iter().any(|word| said.contains(word)))
}

/// Reads what `wanted` names into the database. A damaged database is built anew: all of it comes from the files.
pub fn hydrate(env: &Env, kit_root: &str, wanted: &Wanted) -> Result<Filled, Failure> {
    let path = wanted.db.map_or_else(|| db_path(env), str::to_string);
    let is_shared = || comparable(&path, kit_root) == comparable(&db_path(env), kit_root);
    let dirs = match wanted.root {
        Some(root) if !wanted.allow_unregistered && is_shared() && !is_registered(env, kit_root, root) => return Ok(Filled::Unregistered),
        Some(root) => vec![join(&[root, ".ai"])],
        None => stores(env, kit_root),
    };
    let run = || sync(env, kit_root, &path, &dirs, wanted);
    let done = match run() {
        Err(why) if is_damaged(&why) => discard(env, &path).and_then(|()| run()),
        done => done,
    };
    if let Err(why) = &done {
        // An unwritable cache folder leaves nothing to say it in.
        let _ = fs::write(join(&[&jspath::dirname(Style::native(), &path), FAILED_MARK]), format!("{why}\n"));
    }
    done
}

/// Reads in what an older kit version sharing the database left out of the items it read: the frontmatter and the links
/// added since. Builds nothing. Gives how many files were read; an interrupted run keeps what it has done.
pub fn fill_fronts(env: &Env, kit_root: &str) -> Result<usize, Failure> {
    let path = db_path(env);
    if !Path::new(&path).exists() {
        return Ok(0);
    }
    let lock_wait = lock_wait_ms(env);
    let db = open(&path, lock_wait)?;
    if version(&db)?.as_deref() != Some(SCHEMA_VERSION) {
        return Ok(0);
    }
    let mut writer = open(&path, lock_wait)?;
    let (mut read, mut unread) = (0, Vec::new());
    plan_fronts(&db, &stores(env, kit_root), FILES_AT_ONCE, |plans| {
        let writing = writer.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let counts = apply(&writing, plans)?;
        read += counts.reparsed;
        unread.extend(counts.unread);
        writing.commit()
    })?;
    if unread.is_empty() { Ok(read) } else { Err(Failure::Unread(unread)) }
}
