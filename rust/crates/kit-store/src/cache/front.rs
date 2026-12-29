//! The frontmatter of the items (scripts/item-front.mjs), and the counts read beside it. A kit version that does not know
//! the frontmatter table refreshes items without it, so a row is used only while it is of the file as last read.

use std::collections::HashMap;

use kit_base::{jstext, Env};
use rusqlite::types::Value;
use rusqlite::{params_from_iter, OptionalExtension, Row};

use super::pending::settle;
use super::reader::{ready, with};
use super::Unavailable;

/// Joins an item `i` to its file as last read, `s`, and to that reading's frontmatter, `f`, null when it was not kept.
const HELD: &str = "JOIN source_files s ON s.scope = i.scope AND s.relpath = i.file \
     LEFT JOIN item_front f ON f.scope = s.scope AND f.relpath = s.relpath AND f.mtime = s.mtime AND f.size = s.size";
/// What takes an item out of the open set beside its status, as `q open` has it. The `+` keeps the planner off the index
/// on `rel`, which would read every such link for each item; the one on `from_id` finds an item's few.
const ACTIVE: &str = "i.archived = 0 AND NOT EXISTS (SELECT 1 FROM links l WHERE l.from_id = i.id AND +l.rel = 'superseded_by')";
const OPEN: &str = "i.status IN ('todo', 'doing', 'review')";

#[derive(Clone, Debug, PartialEq)]
pub struct Front {
    pub id: String,
    pub store: String,
    pub status: String,
    pub title: String,
    pub summary: String,
    /// Relative to the store's `.ai` folder, with `/`.
    pub file: String,
    /// Every key of the block but `title` and `summary`; `None` when the database has not read them yet.
    pub fields: Option<HashMap<String, String>>,
}

impl Front {
    /// `None` for a key the block does not have; a key with no value is "".
    pub fn given(&self, key: &str) -> Option<&str> {
        self.fields.as_ref()?.get(key).map(String::as_str)
    }

    pub fn field(&self, key: &str) -> &str {
        self.given(key).unwrap_or("")
    }

    /// A list written `[a, b]` or `a, b`.
    pub fn list(&self, key: &str) -> Vec<String> {
        let text = self.field(key);
        let text = text.strip_prefix('[').unwrap_or(text);
        let bare = |one: &str| {
            let one = jstext::trim(one);
            let one = one.strip_prefix(['"', '\'']).unwrap_or(one);
            one.strip_suffix(['"', '\'']).unwrap_or(one).to_string()
        };
        text.strip_suffix(']').unwrap_or(text).split(',').map(bare).filter(|one| !one.is_empty()).collect()
    }
}

/// Which items of one project's `stores`. An item whose frontmatter is not read yet always comes, whatever the keys.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wanted<'a> {
    pub stores: &'a [&'a str],
    /// Any of these keys has a value; none named: every item.
    pub keys: &'a [&'a str],
    /// Open and not superseded, or a decision.
    pub in_force: bool,
}

fn placeholders(count: usize) -> String {
    vec!["?"; count].join(",")
}

/// Ordered by file.
pub fn fronts(env: &Env, scope: &str, wanted: &Wanted) -> Result<Vec<Front>, Unavailable> {
    ready(env, scope)?;
    let mut sql = format!("SELECT i.id, i.store, i.status, i.title, i.summary, i.file, f.fields FROM items i {HELD} WHERE i.scope = ?");
    let mut params = vec![Value::Text(scope.to_string())];
    if !wanted.stores.is_empty() {
        sql.push_str(&format!(" AND i.store IN ({})", placeholders(wanted.stores.len())));
        params.extend(wanted.stores.iter().map(|s| Value::Text((*s).to_string())));
    }
    if wanted.in_force {
        sql.push_str(&format!(" AND {ACTIVE} AND ({OPEN} OR (i.store = 'decisions' AND i.status NOT IN ('rejected', 'superseded')))"));
    }
    if !wanted.keys.is_empty() {
        let any = vec!["json_extract(f.fields, ?) <> ''"; wanted.keys.len()].join(" OR ");
        sql.push_str(&format!(" AND (f.fields IS NULL OR {any})"));
        params.extend(wanted.keys.iter().map(|key| Value::Text(format!("$.\"{key}\""))));
    }
    sql.push_str(" ORDER BY i.file");
    with(env, |db| {
        let mut statement = db.prepare_cached(&sql)?;
        let rows = statement.query_map(params_from_iter(params), front_of)?;
        rows.collect()
    })
}

fn front_of(row: &Row) -> rusqlite::Result<Front> {
    let text = |at: usize| row.get::<_, Option<String>>(at).map(Option::unwrap_or_default);
    Ok(Front {
        id: text(0)?,
        store: text(1)?,
        status: text(2)?,
        title: text(3)?,
        summary: text(4)?,
        file: text(5)?,
        fields: row.get::<_, Option<String>>(6)?.and_then(|json| serde_json::from_str(&json).ok()),
    })
}

/// An item's id and file, when the file was written, and the values asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Stamped<const N: usize> {
    pub id: String,
    pub file: String,
    pub mtime_ms: f64,
    /// "" for a key the block lacks; `None` when the database has not read the block yet.
    pub values: Option<[String; N]>,
}

/// The items of `store` in `status` with these frontmatter keys, ordered by file.
pub fn stamped<const N: usize>(env: &Env, scope: &str, store: &str, status: &str, keys: [&str; N]) -> Result<Vec<Stamped<N>>, Unavailable> {
    ready(env, scope)?;
    let sql = format!("SELECT i.id, i.file, s.mtime, f.fields FROM items i {HELD} WHERE i.scope = ?1 AND i.store = ?2 AND i.status = ?3 ORDER BY i.file");
    with(env, |db| {
        let mut statement = db.prepare_cached(&sql)?;
        let rows = statement.query_map([scope, store, status], |row| {
            let fields = row.get::<_, Option<String>>(3)?.and_then(|json| serde_json::from_str::<HashMap<String, String>>(&json).ok());
            let values = fields.map(|mut fields| keys.map(|key| fields.remove(key).unwrap_or_default()));
            Ok(Stamped { id: row.get(0)?, file: row.get(1)?, mtime_ms: row.get(2)?, values })
        })?;
        rows.collect()
    })
}

/// One item of any project, with its text after the frontmatter.
pub fn item_text(env: &Env, id: &str) -> Result<Option<(Front, String)>, Unavailable> {
    settle(env)?;
    let sql = format!(
        "SELECT i.id, i.store, i.status, i.title, i.summary, i.file, f.fields, t.body FROM items i {HELD} \
         JOIN items_fts t ON t.rowid = i.fts_rowid WHERE i.id = ?1"
    );
    with(env, |db| db.prepare_cached(&sql)?.query_row([id], |row| Ok((front_of(row)?, row.get(7)?))).optional())
}

/// The tickets of one type that are in none of the `closed` statuses, each with its text after the frontmatter, by file.
pub fn tickets_of_type(env: &Env, scope: &str, kind: &str, closed: &[&str]) -> Result<Vec<(Front, String)>, Unavailable> {
    ready(env, scope)?;
    let sql = format!(
        "SELECT i.id, i.store, i.status, i.title, i.summary, i.file, f.fields, t.body FROM items i {HELD} JOIN items_fts t ON t.rowid = i.fts_rowid \
         WHERE i.scope = ? AND i.store = 'tickets' AND i.type = ? AND i.status NOT IN ({}) ORDER BY i.file",
        placeholders(closed.len())
    );
    with(env, |db| {
        let mut statement = db.prepare_cached(&sql)?;
        let rows = statement.query_map(params_from_iter([scope, kind].iter().chain(closed)), |row| Ok((front_of(row)?, row.get(7)?)))?;
        rows.collect()
    })
}

/// The id and text of each ticket of the project that has a comment and holds `word`, whatever its letter case, by file.
pub fn commented_tickets(env: &Env, scope: &str, word: &str) -> Result<Vec<(String, String)>, Unavailable> {
    ready(env, scope)?;
    with(env, |db| {
        let mut statement = db.prepare_cached(
            "SELECT i.id, t.body FROM items i JOIN items_fts t ON t.rowid = i.fts_rowid WHERE i.scope = ?1 AND i.store = 'tickets' \
             AND EXISTS (SELECT 1 FROM history h WHERE h.item_id = i.id AND +h.event = 'comment') \
             AND instr(lower(t.body), lower(?2)) > 0 ORDER BY i.file",
        )?;
        let rows = statement.query_map([scope, word], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    })
}

/// True when the frontmatter held of this file is of the reading the database has, or it holds nothing of the file.
pub fn front_held(env: &Env, scope: &str, relpath: &str) -> Result<bool, Unavailable> {
    let behind = "SELECT NOT EXISTS (SELECT 1 FROM source_files s WHERE s.scope = ?1 AND s.relpath = ?2 AND NOT EXISTS \
                  (SELECT 1 FROM item_front f WHERE f.scope = s.scope AND f.relpath = s.relpath AND f.mtime = s.mtime AND f.size = s.size))";
    with(env, |db| db.prepare_cached(behind)?.query_row([scope, relpath], |row| row.get(0)))
}

/// True when some file was read without its frontmatter.
pub fn fronts_behind(env: &Env) -> Result<bool, Unavailable> {
    let any = "SELECT EXISTS (SELECT 1 FROM source_files s WHERE NOT EXISTS \
               (SELECT 1 FROM item_front f WHERE f.scope = s.scope AND f.relpath = s.relpath AND f.mtime = s.mtime AND f.size = s.size))";
    with(env, |db| db.query_row(any, [], |row| row.get(0)))
}

/// The time and size of every file the database has read of a project, by its path in the store.
pub fn held_files(env: &Env, scope: &str) -> Result<HashMap<String, (f64, u64)>, Unavailable> {
    with(env, |db| {
        let mut statement = db.prepare_cached("SELECT relpath, mtime, size FROM source_files WHERE scope = ?1")?;
        let rows = statement.query_map([scope], |row| Ok((row.get(0)?, (row.get(1)?, row.get::<_, i64>(2)?.unsigned_abs()))))?;
        rows.collect()
    })
}

/// What tells one content of a project's store folder from another: the count, times and sizes of the files the database
/// has read there. Equal stamps answer every query of that folder alike, so a value derived from one is kept while the
/// stamp holds.
pub fn store_stamp(env: &Env, scope: &str, store: &str) -> Result<(i64, f64, f64), Unavailable> {
    settle(env)?;
    with(env, |db| {
        let mut statement = db.prepare_cached(
            "SELECT COUNT(*), TOTAL(mtime), TOTAL(size) FROM source_files WHERE scope = ?1 AND relpath LIKE ?2 || '/%'",
        )?;
        statement.query_row([scope, store], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
    })
}

/// The `amends:` line of each decision of the project that has one, by the decision's id.
pub fn amendments(env: &Env, scope: &str) -> Result<HashMap<String, String>, Unavailable> {
    ready(env, scope)?;
    with(env, |db| {
        let mut statement = db.prepare_cached(
            "SELECT l.from_id, l.to_id FROM links l JOIN items i ON i.id = l.from_id WHERE l.rel = 'amends' AND i.scope = ?1",
        )?;
        let rows = statement.query_map([scope], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    })
}

/// The title, summary, body and frontmatter of every decision of these projects; one the database lacks adds nothing.
pub fn decision_texts(env: &Env, scopes: &[&str]) -> Result<Vec<String>, Unavailable> {
    settle(env)?;
    let sql = format!(
        "SELECT i.title || ' ' || COALESCE(i.summary, '') || ' ' || t.body || ' ' || COALESCE(f.fields, '') FROM items i {HELD} \
         JOIN items_fts t ON t.rowid = i.fts_rowid WHERE i.store = 'decisions' AND i.scope IN ({})",
        placeholders(scopes.len())
    );
    with(env, |db| {
        let mut statement = db.prepare_cached(&sql)?;
        let rows = statement.query_map(params_from_iter(scopes), |row| row.get(0))?;
        rows.collect()
    })
}

/// The open items of every project, counted by the project part of their id.
pub fn open_counts(env: &Env) -> Result<Vec<(String, usize)>, Unavailable> {
    settle(env)?;
    let sql = format!("SELECT i.id FROM items i WHERE {OPEN} AND {ACTIVE}");
    let ids: Vec<String> = with(env, |db| {
        let mut statement = db.prepare_cached(&sql)?;
        let rows = statement.query_map([], |row| row.get(0))?;
        rows.collect()
    })?;
    let mut counts: HashMap<String, usize> = HashMap::new();
    for id in ids {
        let key = id.split_once('-').map_or("", |(key, _)| key);
        let project = key.starts_with(|c: char| c.is_ascii_alphabetic()) && key.bytes().all(|b| b.is_ascii_alphanumeric());
        *counts.entry(if project { key.to_string() } else { String::new() }).or_default() += 1;
    }
    Ok(counts.into_iter().collect())
}

/// A ticket still `todo` or `doing` though its History records commits that landed for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Landed {
    pub id: String,
    pub title: String,
    pub status: String,
    pub commits: usize,
}

/// `(landed) <sha>`: 7 to 40 hex digits and then no word character.
fn names_commit(detail: &str) -> bool {
    let digits = detail.bytes().take_while(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')).count();
    let next = detail.as_bytes().get(digits);
    (7..=40).contains(&digits) && !next.is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

/// Ordered by file.
pub fn landed_and_open(env: &Env, scope: &str) -> Result<Vec<Landed>, Unavailable> {
    ready(env, scope)?;
    let rows: Vec<(Landed, String)> = with(env, |db| {
        let mut statement = db.prepare_cached(
            "SELECT i.id, COALESCE(i.title, ''), i.status, COALESCE(h.detail, '') FROM items i JOIN history h ON h.item_id = i.id \
             WHERE i.scope = ?1 AND i.store = 'tickets' AND i.archived = 0 AND i.status IN ('todo', 'doing') AND +h.event = 'landed' \
             ORDER BY i.file",
        )?;
        let rows = statement.query_map([scope], |row| {
            Ok((Landed { id: row.get(0)?, title: row.get(1)?, status: row.get(2)?, commits: 1 }, row.get(3)?))
        })?;
        rows.collect()
    })?;
    let mut out: Vec<Landed> = Vec::new();
    for (ticket, _) in rows.into_iter().filter(|(_, detail)| names_commit(detail)) {
        match out.last_mut() {
            Some(last) if last.id == ticket.id => last.commits += 1,
            _ => out.push(ticket),
        }
    }
    Ok(out)
}
