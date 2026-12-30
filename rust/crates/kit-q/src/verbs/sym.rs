//! `q sym`: where a name is defined, implemented or brought in.

use rusqlite::{params_from_iter, Connection};

use super::{by_name, default_kinds, Search, TICKET};
use crate::filter::{excluder, keep, like, Conditions};
use crate::index::extract::{symbols, Symbol};
use crate::index::source::File;
use crate::row::Row;
use crate::{Rows, Stop};

/// The kinds of symbol in the order an answer shows them; any other comes last.
const ORDER: &[&[&str]] =
    &[&["fn"], &["struct", "enum", "trait", "class", "type"], &["const", "var", "macro"], &["mod"], &["impl"], &["use"], &["heading", "section"]];

pub(super) fn rank(kind: &str) -> usize {
    ORDER.iter().position(|kinds| kinds.contains(&kind)).unwrap_or(ORDER.len())
}

type Found = (String, Symbol);

fn indexed(db: &Connection, search: &Search, kinds: &[String]) -> rusqlite::Result<Vec<Found>> {
    let (text, flags) = (search.text, search.flags);
    let mut conditions = Conditions::new(flags, kinds);
    if !text.is_empty() && flags.fuzzy {
        conditions.and(r"s.name LIKE ? ESCAPE '\'", &[format!("%{}%", like(text))]);
    } else if !text.is_empty() {
        conditions.and("s.name = ?", &[text.to_string()]);
    }
    if let Some(types) = &flags.types {
        conditions.one_of("s.type", types);
    }
    let sql = format!("SELECT f.path, s.line, s.type, s.name, s.scope FROM symbols s JOIN files f ON f.id = s.file_id WHERE {}", conditions.text());
    let mut query = db.prepare(&sql)?;
    let rows = query.query_map(params_from_iter(conditions.values.iter()), |row| {
        Ok((row.get(0)?, Symbol { line: row.get(1)?, kind: row.get(2)?, name: row.get(3)?, scope: row.get(4)? }))
    })?;
    rows.collect()
}

fn read(files: &[&File], search: &Search) -> Vec<Found> {
    let (text, flags) = (search.text, search.flags);
    let lowered = text.to_lowercase();
    let is_wanted = |symbol: &Symbol| {
        let named = text.is_empty() || if flags.fuzzy { symbol.name.to_lowercase().contains(&lowered) } else { symbol.name == text };
        named && flags.types.as_ref().is_none_or(|types| types.contains(&symbol.kind))
    };
    let of_file = |file: &&File| {
        let bytes = kit_base::local_files::read(&file.abs).unwrap_or_default();
        let found = symbols(&file.lang, &String::from_utf8_lossy(&bytes), &file.rel);
        found.into_iter().filter(is_wanted).map(|symbol| (file.rel.clone(), symbol)).collect::<Vec<_>>()
    };
    files.iter().flat_map(of_file).collect()
}

pub(super) fn row(loc: String, kind: &str, name: String, scope: &str) -> Row {
    Row::new(vec![("loc", loc), ("type", kind.to_string()), ("name", name), ("scope", scope.to_string())])
}

pub fn rows(search: &Search) -> Rows {
    let flags = search.flags;
    let kinds = flags.kinds.clone().unwrap_or_else(default_kinds);
    let index = search.indexes.of(search.ctx, search.source, search.root, kinds.iter().any(|kind| kind == TICKET))?;
    let is_dropped = excluder(flags);
    let mut found = match &index.db {
        Some(db) => indexed(db, search, &kinds).map_err(Stop::message)?,
        None => read(&keep(&index.files, flags, &kinds), search),
    };
    found.retain(|(path, _)| !is_dropped(path));
    found.sort_by(|(a_path, a), (b_path, b)| rank(&a.kind).cmp(&rank(&b.kind)).then_with(|| by_name(a_path, b_path)).then(a.line.cmp(&b.line)));
    let kept = flags.kept(found.len());
    let more = found.len() - kept;
    let mut out: Vec<Row> = found.into_iter().take(kept).map(|(path, s)| row(format!("{path}:{}", s.line), &s.kind, s.name, &s.scope)).collect();
    if more > 0 {
        out.push(row(String::new(), "", format!("+{more} more — --limit 0 for all"), ""));
    }
    Ok(out)
}
