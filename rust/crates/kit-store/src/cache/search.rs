//! Full-text search over the titles and bodies of the items (`fts` of scripts/q-lib.mjs).

use kit_base::Env;
use rusqlite::params_from_iter;
use rusqlite::types::Value;

use super::pending::settle;
use super::reader::with;
use super::Unavailable;

/// The column of `items_fts` an excerpt is cut from: the body.
const EXCERPT_COLUMN: i64 = 2;
/// Words around a match in its excerpt.
const EXCERPT_WORDS: i64 = 8;
/// What LIMIT takes for no limit.
const NO_LIMIT: i64 = -1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub scope: String,
    pub id: String,
    pub kind: Option<String>,
    pub status: Option<String>,
    pub title: Option<String>,
    /// The words around the match, the match in brackets.
    pub excerpt: String,
    pub body: String,
}

/// The items `expression` matches (the MATCH language of FTS5), best first. No `scopes` is every project, no `limit`
/// every item.
pub fn search(env: &Env, expression: &str, scopes: &[String], limit: Option<usize>) -> Result<Vec<Hit>, Unavailable> {
    settle(env)?;
    let only = if scopes.is_empty() { String::new() } else { format!(" AND i.scope IN ({})", vec!["?"; scopes.len()].join(",")) };
    let sql = format!(
        "SELECT i.scope, f.id, i.type, i.status, i.title, snippet(items_fts, ?, '[', ']', '…', ?), f.body
         FROM items_fts f JOIN items i ON i.id = f.id
         WHERE items_fts MATCH ?{only} ORDER BY rank LIMIT ?"
    );
    let most = limit.map_or(NO_LIMIT, |limit| i64::try_from(limit).unwrap_or(NO_LIMIT));
    let params = [Value::Integer(EXCERPT_COLUMN), Value::Integer(EXCERPT_WORDS), Value::Text(expression.to_string())]
        .into_iter()
        .chain(scopes.iter().cloned().map(Value::Text))
        .chain([Value::Integer(most)]);
    with(env, |db| {
        let mut statement = db.prepare_cached(&sql)?;
        let rows = statement.query_map(params_from_iter(params), |row| {
            let body: Option<String> = row.get(6)?;
            Ok(Hit {
                scope: row.get(0)?,
                id: row.get(1)?,
                kind: row.get(2)?,
                status: row.get(3)?,
                title: row.get(4)?,
                excerpt: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                body: body.unwrap_or_default(),
            })
        })?;
        rows.collect()
    })
}
