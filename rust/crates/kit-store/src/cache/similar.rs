//! Items whose text shares words with a proposed title, best match first (`similar` of scripts/q-lib.mjs).

use kit_base::Env;
use rusqlite::params_from_iter;
use rusqlite::types::Value;

use super::pending::settle;
use super::reader::with;
use super::Unavailable;
use crate::js::pattern;

/// A list to look through, not a dump.
pub const HITS: usize = 25;
/// Words this short or shorter say nothing about a title.
const SHORT: usize = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Similar {
    pub id: String,
    pub kind: String,
    pub status: String,
    pub title: String,
    /// Higher is closer.
    pub score: f64,
}

/// The words of a text that count: a letter, then letters or digits, longer than two.
pub fn terms(text: &str) -> Vec<String> {
    let text = text.to_lowercase();
    pattern!(r"[a-z][a-z\d]*").find_iter(&text).map(|word| word.as_str()).filter(|word| word.len() > SHORT).map(str::to_string).collect()
}

/// The unarchived items of `store` that are not superseded and share a word with `text`. No `scopes` is every project.
pub fn similar(env: &Env, store: &str, scopes: &[&str], text: &str) -> Result<Vec<Similar>, Unavailable> {
    settle(env)?;
    let words = terms(text);
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let only = if scopes.is_empty() { String::new() } else { format!(" AND i.scope IN ({})", vec!["?"; scopes.len()].join(",")) };
    let sql = format!(
        "SELECT i.id, i.type, i.status, i.title, -rank FROM items_fts f JOIN items i ON i.id = f.id
         WHERE items_fts MATCH ? AND i.store = ? AND i.archived = 0 AND i.status <> 'superseded'{only} ORDER BY rank LIMIT ?"
    );
    let named = [words.join(" OR "), store.to_string()].into_iter().chain(scopes.iter().map(|scope| (*scope).to_string()));
    let params: Vec<Value> = named.map(Value::Text).chain([Value::Integer(HITS as i64)]).collect();
    with(env, |db| {
        let mut statement = db.prepare_cached(&sql)?;
        let rows = statement.query_map(params_from_iter(params), |row| {
            let text = |at: usize| row.get::<_, Option<String>>(at).map(Option::unwrap_or_default);
            Ok(Similar { id: text(0)?, kind: text(1)?, status: text(2)?, title: text(3)?, score: row.get(4)? })
        })?;
        rows.collect()
    })
}
