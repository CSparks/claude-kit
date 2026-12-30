//! `fill_parity fill <kit root>` builds the database `CLAUDE_KIT_DB` names from the registered stores.
//! `fill_parity compare <one.db> <other.db>` prints, table by table, the rows only one of them holds.

use std::collections::HashMap;
use std::time::Instant;

use kit_base::Env;
use kit_store::cache::fill::{hydrate, Wanted};
use rusqlite::types::Value;
use rusqlite::Connection;

const SHOWN: usize = 6;
const SHOWN_CHARS: usize = 300;
const QUERIES: &[(&str, &str)] = &[
    ("items", "SELECT id, scope, store, type, status, priority, title, summary, body_len, parent, milestone, num, archived, file FROM items"),
    ("texts", "SELECT f.id, f.title, f.body FROM items i JOIN items_fts f ON f.rowid = i.fts_rowid"),
    ("links", "SELECT from_id, rel, to_id FROM links"),
    ("aka", "SELECT item_id, alias FROM aka"),
    ("artifacts", "SELECT path, produced_by, informs FROM artifacts"),
    ("history", "SELECT item_id, ts, event, detail FROM history"),
    ("source_files", "SELECT relpath, scope, mtime, size FROM source_files"),
    ("item_front", "SELECT relpath, scope, mtime, size, fields FROM item_front"),
];

fn rows(path: &str, sql: &str) -> rusqlite::Result<HashMap<String, usize>> {
    let db = Connection::open(path)?;
    let mut statement = db.prepare(sql)?;
    let columns = statement.column_count();
    let found = statement.query_map([], |row| {
        let cells = (0..columns).map(|at| row.get::<_, Value>(at)).collect::<Result<Vec<_>, _>>()?;
        Ok(format!("{cells:?}"))
    })?;
    let mut counts = HashMap::new();
    for row in found {
        *counts.entry(row?).or_insert(0) += 1;
    }
    Ok(counts)
}

fn compare(one: &str, other: &str) -> rusqlite::Result<()> {
    for (name, sql) in QUERIES {
        let (first, second) = (rows(one, sql)?, rows(other, sql)?);
        let only = |a: &HashMap<String, usize>, b: &HashMap<String, usize>| {
            let mut left: Vec<String> = a.iter().filter(|(row, count)| b.get(*row) != Some(*count)).map(|(row, _)| row.clone()).collect();
            left.sort();
            left
        };
        let (left, right) = (only(&first, &second), only(&second, &first));
        println!("{name}: {} rows, {} only in the first, {} only in the second", first.values().sum::<usize>(), left.len(), right.len());
        for (side, rows) in [("<", &left), (">", &right)] {
            for row in rows.iter().take(SHOWN) {
                println!("  {side} {}", row.chars().take(SHOWN_CHARS).collect::<String>());
            }
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["fill", kit_root] => {
            let started = Instant::now();
            let done = hydrate(&Env::from_process(), kit_root, &Wanted::default());
            println!("{done:?} in {} ms", started.elapsed().as_millis());
        }
        ["compare", one, other] => compare(one, other).expect("two databases"),
        _ => println!("fill_parity fill <kit root> | compare <one.db> <other.db>"),
    }
}
