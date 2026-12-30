//! The verbs that follow the links between items, or count them (the canned queries of scripts/q-lib.mjs, scripts/provenance.mjs).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use kit_base::jstext::trim;
use kit_store::cache::select::Record;
use kit_store::cache::trail::{clip, is_target, store_rank, trail as ancestors, GIST_UNITS, UP};
use kit_store::tickets::id_utils::{compare_ids, format_item_id, read_id_config, STORE_TYPE};
use serde_json::{json, Value};

use super::{text_of, Asked, MORE, OPEN};
use crate::ctx::join;
use crate::Stop;

pub const CHILDREN: &str = "SELECT id, type, status, title FROM items WHERE parent = ? ORDER BY id";
pub const BACKLINKS: &str = "SELECT i.id, i.type, i.status, l.rel, i.title
       FROM links l JOIN items i ON i.id = l.from_id
       WHERE l.to_id = ? ORDER BY l.rel, i.id";
pub const BY_COMMIT: &str = "SELECT i.id, i.type, i.status, l.rel, i.title
       FROM links l JOIN items i ON i.id = l.from_id
       WHERE l.to_id = ? AND l.rel IN ('caused_by','fixed_by') ORDER BY l.rel, i.id";
pub const HISTORY: &str = "SELECT ts, event, detail FROM history WHERE item_id = ? ORDER BY ts DESC";
/// What the database says of a query that lacks its word.
const UNBOUND: &str = "Provided value cannot be bound to SQLite parameter 1.";
const PRIORITIES: [&str; 4] = ["critical", "high", "medium", "low"];

fn list(rows: Vec<Record>) -> Value {
    Value::Array(rows.into_iter().map(Value::Object).collect())
}

/// The rows of a query about one id or commit.
pub fn about(asked: &Asked, sql: &str) -> Result<Value, Stop> {
    let id = asked.args.first().ok_or_else(|| Stop::message(UNBOUND))?;
    asked.select(sql, &[id]).map(list)
}

/// `sql` for the project the first word names; `{only}` in it is where the project stands.
fn scoped(asked: &Asked, sql: &str, only: &str) -> Result<Value, Stop> {
    let scope = asked.scope(asked.args.first().map(String::as_str));
    if scope.is_empty() {
        return asked.select(&sql.replace("{only}", ""), &[]).map(list);
    }
    asked.select(&sql.replace("{only}", only), &[&scope]).map(list)
}

pub fn rundown(asked: &Asked) -> Result<Value, Stop> {
    let sql = "SELECT scope,
                SUM(status IN ('todo','doing','review')) AS open,
                SUM(status='doing') AS doing,
                SUM(status='review') AS review
         FROM items WHERE archived = 0{only} GROUP BY scope ORDER BY scope";
    scoped(asked, sql, " AND scope = ?")
}

pub fn regressions(asked: &Asked) -> Result<Value, Stop> {
    let sql = "SELECT i.id, i.title,
                rf.to_id AS regressed_from, cb.to_id AS causing_commit, fb.to_id AS fixed_commit
         FROM items i
         LEFT JOIN links rf ON rf.from_id = i.id AND rf.rel = 'regressed_from'
         LEFT JOIN links cb ON cb.from_id = i.id AND cb.rel = 'caused_by'
         LEFT JOIN links fb ON fb.from_id = i.id AND fb.rel = 'fixed_by'
         WHERE i.store = 'tickets'{only} ORDER BY i.id";
    scoped(asked, sql, " AND i.scope = ?")
}

pub fn supersedes(asked: &Asked) -> Result<Value, Stop> {
    let sql = "SELECT i.id, i.status, i.title, s.to_id AS supersedes
         FROM items i
         LEFT JOIN links s ON s.from_id = i.id AND s.rel = 'supersedes'
         WHERE i.store = 'tickets'{only} ORDER BY i.id";
    scoped(asked, sql, " AND i.scope = ?")
}

/// What an item came from, itself first.
pub fn trail(asked: &Asked) -> Result<Value, Stop> {
    let id = asked.args.first().map_or("", String::as_str);
    let found = ancestors(&asked.ctx.env, id).map_err(Stop::message)?;
    let row = |of: kit_store::cache::trail::Ancestor| {
        json!({ "id": of.id, "store": of.store, "rel": of.rel, "depth": of.depth, "summary": of.summary, "more": if of.more { MORE } else { "" } })
    };
    Ok(Value::Array(found.into_iter().map(row).collect()))
}

/// The open tickets and the decisions that point at nothing they came from.
pub fn orphans(asked: &Asked) -> Result<Value, Stop> {
    let scope = asked.scope(asked.args.first().map(String::as_str));
    let links = asked.select("SELECT from_id, rel, to_id FROM links", &[])?;
    let has_origin: HashSet<&str> =
        links.iter().filter(|link| UP.contains(&text_of(link, "rel")) && is_target(text_of(link, "to_id"))).map(|link| text_of(link, "from_id")).collect();
    let items = asked.select("SELECT id, scope, store, type, status, priority, title, summary FROM items WHERE archived = 0 AND store IN ('tickets','decisions')", &[])?;
    let is_due = |item: &&Record| text_of(item, "store") == "decisions" || OPEN.contains(&text_of(item, "status"));
    let mut found: Vec<&Record> = items
        .iter()
        .filter(|item| (scope.is_empty() || text_of(item, "scope") == scope) && !has_origin.contains(text_of(item, "id")))
        .filter(is_due)
        .collect();
    let priority = |item: &Record| PRIORITIES.iter().position(|name| *name == text_of(item, "priority").to_lowercase()).unwrap_or(PRIORITIES.len());
    found.sort_by(|a, b| {
        let rank = |item: &Record| (store_rank(text_of(item, "store")), priority(item));
        rank(a).cmp(&rank(b)).then_with(|| compare_ids(text_of(a, "id"), text_of(b, "id")))
    });
    let row = |item: &Record| {
        let gist = [text_of(item, "summary"), text_of(item, "title")].into_iter().find(|gist| !gist.is_empty()).unwrap_or_default();
        json!({ "id": item["id"], "store": item["store"], "type": item["type"], "status": item["status"], "priority": text_of(item, "priority"), "summary": clip(gist, GIST_UNITS) })
    };
    Ok(Value::Array(found.into_iter().map(row).collect()))
}

/// The store a word names: its folder, one of it, or its letter.
fn store(word: Option<&String>) -> Result<&'static str, Stop> {
    let word = trim(word.map_or("", String::as_str));
    let given = word.to_lowercase();
    let is_named = |(store, letter): &&(&str, &str)| given == *store || Some(given.as_str()) == store.strip_suffix('s') || given == letter.to_lowercase();
    STORE_TYPE.iter().find(is_named).map(|(store, _)| *store).ok_or_else(|| {
        let known = STORE_TYPE.iter().map(|(store, _)| *store).collect::<Vec<_>>().join(" | ");
        let expected = format!("expected one of: {known} (singular or the id letter also works)");
        Stop::message(if word.is_empty() { format!("a store is required — {expected}") } else { format!("unknown store '{word}' — {expected}") })
    })
}

/// The first free id of a store: one past its highest.
pub fn next_id(asked: &Asked) -> Result<Value, Stop> {
    let scope = trim(asked.args.first().map_or("", String::as_str));
    if scope.is_empty() {
        return Err(Stop::message("a scope is required — a project id key such as KIT (`q rundown` lists the keys the cache holds)"));
    }
    let store = store(asked.args.get(1))?;
    let highest = asked.select("SELECT MAX(num) AS m FROM items WHERE scope = ? AND store = ?", &[scope, store])?;
    let next = highest.first().and_then(|row| row["m"].as_u64()).unwrap_or(0) + 1;
    let pad = read_id_config(Path::new(&join(&[asked.root.as_str(), ".ai"]))).pad;
    Ok(json!([{ "id": format_item_id(scope, store, next, pad), "scope": scope, "store": store, "num": next }]))
}

/// The numbers missing below the highest of each store, in the order the stores come.
fn gaps(numbered: &[Record]) -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    let mut held: HashMap<String, HashSet<u64>> = HashMap::new();
    for row in numbered {
        let of = format!("{}/{}", text_of(row, "scope"), text_of(row, "store"));
        if !held.contains_key(&of) {
            order.push(of.clone());
        }
        held.entry(of).or_default().extend(row["num"].as_u64());
    }
    let missing = |of: &String| {
        let numbers = &held[of];
        let highest = numbers.iter().max().copied().unwrap_or(0);
        (1..highest).filter(|number| !numbers.contains(number)).map(|number| format!("{of}#{number}")).collect::<Vec<_>>()
    };
    order.iter().flat_map(missing).collect()
}

pub fn integrity(asked: &Asked) -> Result<Value, Stop> {
    let orphan_parents = asked.select(
        "SELECT i.id, i.parent FROM items i
         WHERE i.parent IS NOT NULL AND i.parent <> ''
           AND NOT EXISTS (SELECT 1 FROM items p WHERE p.id = i.parent)",
        &[],
    )?;
    let dangling = asked.select(
        "SELECT DISTINCT l.from_id, l.rel, l.to_id FROM links l
         WHERE NOT EXISTS (SELECT 1 FROM items i WHERE i.id = l.to_id)
           AND l.to_id LIKE '%-%' ORDER BY l.from_id",
        &[],
    )?;
    let numbered = asked.select("SELECT scope, store, num FROM items WHERE num IS NOT NULL", &[])?;
    let collisions = asked.select("SELECT scope, store, num, COUNT(*) c FROM items WHERE num IS NOT NULL GROUP BY scope, store, num HAVING c > 1", &[])?;
    Ok(json!({ "orphanParents": list(orphan_parents), "danglingLinks": list(dangling), "gaps": gaps(&numbered), "collisions": list(collisions) }))
}
