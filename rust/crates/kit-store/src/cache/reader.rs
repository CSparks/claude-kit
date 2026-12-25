//! One read-only connection per database, shared by every thread under a short lock. It is let go once idle: on Windows
//! an open handle would stop a schema rebuild from deleting the file.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, Once, PoisonError};
use std::time::{Duration, Instant};

use kit_base::Env;
use rusqlite::types::Value;
use rusqlite::{params_from_iter, Connection, OpenFlags};

use super::{db_path, pending, Unavailable};

/// An idle connection is closed after this long.
pub const RELEASE_AFTER_MS: u64 = 1_000;
const BUSY_TIMEOUT_MS: u64 = 100;

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub store: String,
    pub kind: String,
    pub status: String,
    pub priority: String,
    pub title: String,
    /// Relative to the store's `.ai` folder, with `/`.
    pub file: String,
    /// The file's time as last read into the database.
    pub mtime_ms: f64,
}

/// Which items of one project. An empty list leaves that column open.
#[derive(Clone, Copy, Debug, Default)]
pub struct Query<'a> {
    pub scope: &'a str,
    pub stores: &'a [&'a str],
    pub statuses: &'a [&'a str],
    pub ids: &'a [&'a str],
}

struct Held {
    connection: Connection,
    used: Instant,
}

fn held() -> MutexGuard<'static, HashMap<String, Held>> {
    static HELD: LazyLock<Mutex<HashMap<String, Held>>> = LazyLock::new(Mutex::default);
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

fn release_when_idle() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let idle = Duration::from_millis(RELEASE_AFTER_MS);
        // Without the thread a connection stays open, which costs only the rebuild that another process retries.
        let _ = std::thread::Builder::new().name("cache-release".into()).spawn(move || loop {
            std::thread::sleep(idle);
            held().retain(|_, kept| kept.used.elapsed() < idle);
        });
    });
}

fn open(path: &str) -> rusqlite::Result<Connection> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    connection.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))?;
    Ok(connection)
}

fn with<T>(env: &Env, ask: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T, Unavailable> {
    let path = db_path(env);
    let fail = |why: rusqlite::Error| Unavailable(format!("{path}: {why}"));
    let mut connections = held();
    let mut kept = match connections.remove(&path) {
        Some(kept) => kept,
        None => Held { connection: open(&path).map_err(fail)?, used: Instant::now() },
    };
    // A connection whose query failed is dropped, so the next one opens the file afresh.
    let answer = ask(&kept.connection).map_err(fail)?;
    kept.used = Instant::now();
    connections.insert(path, kept);
    drop(connections);
    release_when_idle();
    Ok(answer)
}

/// Closes the connection to this database, so the process about to write it may also rebuild it.
pub fn release(env: &Env) {
    held().remove(&db_path(env));
}

/// `column IN (?, ?)` for the values given, added to the query and its parameters.
fn narrow(sql: &mut String, params: &mut Vec<Value>, column: &str, values: &[&str]) {
    if values.is_empty() {
        return;
    }
    sql.push_str(&format!(" AND {column} IN ({})", vec!["?"; values.len()].join(",")));
    params.extend(values.iter().map(|v| Value::Text((*v).to_string())));
}

/// True when the database has read any file of this project.
pub fn is_indexed(env: &Env, scope: &str) -> Result<bool, Unavailable> {
    with(env, |db| db.query_row("SELECT EXISTS(SELECT 1 FROM source_files WHERE scope = ?1)", [scope], |row| row.get(0)))
}

/// The items a query names, ordered by file. A project the database has not read is `Unavailable`, not empty.
pub fn items(env: &Env, query: &Query) -> Result<Vec<Item>, Unavailable> {
    env.once("cache-wait", "", |_| pending::wait());
    if !is_indexed(env, query.scope)? {
        return Err(Unavailable(format!("it holds nothing of project {}", query.scope)));
    }
    let mut sql = "SELECT i.id, i.store, i.type, i.status, i.priority, i.title, i.file, s.mtime FROM items i \
                   JOIN source_files s ON s.relpath = i.file AND s.scope = ?1 WHERE i.scope = ?1"
        .to_string();
    let mut params = vec![Value::Text(query.scope.to_string())];
    narrow(&mut sql, &mut params, "i.store", query.stores);
    narrow(&mut sql, &mut params, "i.status", query.statuses);
    narrow(&mut sql, &mut params, "i.id", query.ids);
    sql.push_str(" ORDER BY i.file");
    with(env, |db| {
        let mut statement = db.prepare_cached(&sql)?;
        let rows = statement.query_map(params_from_iter(params), |row| {
            let text = |at: usize| row.get::<_, Option<String>>(at).map(Option::unwrap_or_default);
            Ok(Item {
                id: text(0)?,
                store: text(1)?,
                kind: text(2)?,
                status: text(3)?,
                priority: text(4)?,
                title: text(5)?,
                file: text(6)?,
                mtime_ms: row.get::<_, Option<f64>>(7)?.unwrap_or_default(),
            })
        })?;
        rows.collect()
    })
}

/// An item with the text the database read from its file.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub id: String,
    pub store: String,
    pub status: String,
    pub title: String,
    pub summary: String,
    /// Relative to the store's `.ai` folder, with `/`.
    pub file: String,
    /// The file after its frontmatter, trimmed.
    pub body: String,
    pub supersedes: String,
    pub superseded_by: String,
}

/// The items of these stores, less those in a `closed` status (lower case), with their text, ordered by file.
pub fn documents(env: &Env, scope: &str, stores: &[&str], closed: &[&str]) -> Result<Vec<Document>, Unavailable> {
    env.once("cache-wait", "", |_| pending::wait());
    if !is_indexed(env, scope)? {
        return Err(Unavailable(format!("it holds nothing of project {scope}")));
    }
    let edge = |rel: &str| format!("(SELECT to_id FROM links l WHERE l.from_id = i.id AND l.rel = '{rel}' LIMIT 1)");
    let mut sql = format!(
        "SELECT i.id, i.store, i.status, i.title, i.summary, i.file, f.body, {}, {} FROM items i \
         JOIN items_fts f ON f.rowid = i.fts_rowid WHERE i.scope = ?1",
        edge("supersedes"),
        edge("superseded_by")
    );
    let mut params = vec![Value::Text(scope.to_string())];
    narrow(&mut sql, &mut params, "i.store", stores);
    if !closed.is_empty() {
        sql.push_str(&format!(" AND lower(COALESCE(i.status, '')) NOT IN ({})", vec!["?"; closed.len()].join(",")));
        params.extend(closed.iter().map(|v| Value::Text((*v).to_string())));
    }
    sql.push_str(" ORDER BY i.file");
    with(env, |db| {
        let mut statement = db.prepare_cached(&sql)?;
        let rows = statement.query_map(params_from_iter(params), |row| {
            let text = |at: usize| row.get::<_, Option<String>>(at).map(Option::unwrap_or_default);
            Ok(Document {
                id: text(0)?,
                store: text(1)?,
                status: text(2)?,
                title: text(3)?,
                summary: text(4)?,
                file: text(5)?,
                body: text(6)?,
                supersedes: text(7)?,
                superseded_by: text(8)?,
            })
        })?;
        rows.collect()
    })
}

/// True when the database read the file at this time and size, or, for `None`, holds nothing of a file that is gone.
pub fn unchanged(env: &Env, scope: &str, relpath: &str, stat: Option<(f64, u64)>) -> Result<bool, Unavailable> {
    with(env, |db| {
        let mut statement = db.prepare_cached("SELECT mtime, size FROM source_files WHERE scope = ?1 AND relpath = ?2")?;
        let mut rows = statement.query([scope, relpath])?;
        let read = match rows.next()? {
            Some(row) => Some((row.get::<_, f64>(0)?, row.get::<_, i64>(1)?)),
            None => None,
        };
        Ok(match (read, stat) {
            (None, None) => true,
            (Some((mtime, size)), Some((now, length))) => mtime == now && u64::try_from(size) == Ok(length),
            _ => false,
        })
    })
}

/// Opens the database and touches its pages, so the first hook does not pay for it. Call off the request path.
pub fn warm(env: &Env) -> Result<(), Unavailable> {
    with(env, |db| db.query_row("SELECT count(*) FROM items WHERE status IN ('todo','doing','review')", [], |_| Ok(())))
}
