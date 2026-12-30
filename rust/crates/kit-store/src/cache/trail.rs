//! What an item came from: the walk up its links (`trail` of scripts/q-lib.mjs, `walkAncestry` of scripts/q-model.mjs).

use std::collections::HashSet;

use kit_base::Env;
use rusqlite::{Connection, OptionalExtension};

use super::pending::settle;
use super::reader::with;
use super::Unavailable;
use crate::js::pattern;
use crate::questions::js::{utf16_len, utf16_prefix};
use crate::tickets::id_utils::compare_ids;

/// The links that lead to where an item came from. `superseded_by` and `fixed_by` lead away from it.
pub const UP: [&str; 6] = ["link", "parent", "supersedes", "regressed_from", "introduced_by", "caused_by"];
/// Decisions and documents first: they are to be read before acting.
const STORE_ORDER: [(&str, u8); 7] = [("decisions", 0), ("research", 1), ("docs", 1), ("requests", 2), ("questions", 3), ("tickets", 4), ("notes", 5)];
const LAST: u8 = 9;
/// The length of the one line that stands for an item in a list.
pub const GIST_UNITS: usize = 80;
pub const SELF: &str = "self";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ancestor {
    pub id: String,
    pub store: String,
    pub rel: String,
    pub depth: usize,
    /// The summary or title, cut to one line.
    pub summary: String,
    /// There is more to read than the summary.
    pub more: bool,
}

struct Node {
    store: String,
    title: String,
    summary: String,
    body_len: i64,
}

/// The place of a store in a list of what an item came from.
pub fn store_rank(store: &str) -> u8 {
    STORE_ORDER.iter().find(|(name, _)| *name == store).map_or(LAST, |(_, rank)| *rank)
}

/// One line of at most `most` UTF-16 units.
pub fn clip(text: &str, most: usize) -> String {
    let line = pattern!(r"\s+").replace_all(text, " ");
    let line = kit_base::jstext::trim(&line);
    if utf16_len(line) <= most { line.to_string() } else { format!("{}…", utf16_prefix(line, most - 1)) }
}

fn is_commit(id: &str) -> bool {
    pattern!(r"(?i)^[0-9a-f]{7,40}$").is_match(id)
}

/// True for an item id or a commit. Older items hold a sentence where a link belongs.
pub fn is_target(id: &str) -> bool {
    pattern!(r"^[A-Za-z][A-Za-z0-9]*-[A-Za-z]?\d+$").is_match(id) || is_commit(id)
}

fn node(db: &Connection, id: &str) -> rusqlite::Result<Option<Node>> {
    let mut statement = db.prepare_cached("SELECT store, title, summary, body_len FROM items WHERE id = ?")?;
    let read = |row: &rusqlite::Row| {
        let text = |at: usize| row.get::<_, Option<String>>(at).map(Option::unwrap_or_default);
        Ok(Node { store: text(0)?, title: text(1)?, summary: text(2)?, body_len: row.get::<_, Option<i64>>(3)?.unwrap_or_default() })
    };
    statement.query_row([id], read).optional()
}

fn edges(db: &Connection, id: &str) -> rusqlite::Result<Vec<(String, String)>> {
    let mut statement = db.prepare_cached("SELECT rel, to_id FROM links WHERE from_id = ? ORDER BY rowid")?;
    let rows = statement.query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

fn row(id: &str, node: Option<Node>, rel: &str, depth: usize) -> Ancestor {
    let (id, rel) = (id.to_string(), rel.to_string());
    let Some(node) = node else {
        let (store, summary) = if is_commit(&id) { ("commit", "(commit)".to_string()) } else { ("missing", format!("(not in cache: {id})")) };
        return Ancestor { summary: clip(&summary, GIST_UNITS), id, store: store.to_string(), rel, depth, more: false };
    };
    let gist = if node.summary.is_empty() { &node.title } else { &node.summary };
    let more = node.body_len > 0 || (node.summary.is_empty() && utf16_len(&node.title) > GIST_UNITS);
    Ancestor { id, rel, depth, summary: clip(gist, GIST_UNITS), more, store: node.store }
}

/// The item itself, then each item it leads up to, once, by its shortest way. Empty for an id the database does not hold.
pub fn trail(env: &Env, id: &str) -> Result<Vec<Ancestor>, Unavailable> {
    settle(env)?;
    with(env, |db| {
        let mut seen = HashSet::from([id.to_string()]);
        let (mut found, mut frontier, mut depth) = (Vec::new(), vec![id.to_string()], 0);
        while !frontier.is_empty() {
            depth += 1;
            let mut next = Vec::new();
            for from in frontier {
                for (rel, to) in edges(db, &from)? {
                    if UP.contains(&rel.as_str()) && is_target(&to) && seen.insert(to.clone()) {
                        found.push(row(&to, node(db, &to)?, &rel, depth));
                        next.push(to);
                    }
                }
            }
            frontier = next;
        }
        found.sort_by(|a, b| store_rank(&a.store).cmp(&store_rank(&b.store)).then(a.depth.cmp(&b.depth)).then_with(|| compare_ids(&a.id, &b.id)));
        let origin = node(db, id)?.map(|node| row(id, Some(node), SELF, 0));
        Ok(origin.into_iter().chain(found).collect())
    })
}
