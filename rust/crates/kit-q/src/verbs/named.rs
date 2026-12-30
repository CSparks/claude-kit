//! Definitions in code whose name is a word of a query, or holds one as a part (`ftsCodeDefs`, scripts/code-index-query.mjs).

use std::cmp::Reverse;
use std::sync::LazyLock;

use regex::Regex;
use rusqlite::{params_from_iter, Connection};

use super::{by_name, sym, Search};
use crate::filter::{drop_legacy, excluder};
use crate::flags::Flags;
use crate::index::extract::Symbol;
use crate::row::Row;

/// Symbols that name no thing of their own.
const NO_DEFINITION: [&str; 4] = ["use", "impl", "heading", "section"];
const SHOWN: usize = 5;
const SHORTEST_TERM: usize = 3;

fn compiled(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a pattern of this crate compiles")
}

static OPERATOR: LazyLock<Regex> = LazyLock::new(|| compiled(r"(?-u:\b)(?:AND|OR|NOT)(?-u:\b)"));
static TERM: LazyLock<Regex> = LazyLock::new(|| compiled("[a-z][a-z0-9]*"));
static HUMP: LazyLock<Regex> = LazyLock::new(|| compiled("([a-z0-9])([A-Z])"));

fn terms(query: &str) -> Vec<String> {
    let lowered = OPERATOR.replace_all(query, " ").to_lowercase();
    let mut out: Vec<String> = Vec::new();
    for term in TERM.find_iter(&lowered).map(|term| term.as_str()) {
        if term.len() >= SHORTEST_TERM && !out.iter().any(|known| known == term) {
            out.push(term.to_string());
        }
    }
    out
}

/// The words of a name in camel or snake case, in small letters.
fn words(name: &str) -> Vec<String> {
    let parted = HUMP.replace_all(name, "$1 $2").to_lowercase();
    parted.split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit())).filter(|word| !word.is_empty()).map(str::to_string).collect()
}

fn holding(db: &Connection, terms: &[String]) -> rusqlite::Result<Vec<(String, Symbol)>> {
    let sql = format!(
        "SELECT f.path, s.line, s.type, s.name, s.scope FROM symbols s JOIN files f ON f.id = s.file_id
         WHERE f.kind = 'code' AND s.type NOT IN ({}) AND ({})",
        vec!["?"; NO_DEFINITION.len()].join(","),
        vec!["s.name LIKE ?"; terms.len()].join(" OR ")
    );
    let values = NO_DEFINITION.iter().map(|kind| kind.to_string()).chain(terms.iter().map(|term| format!("%{term}%")));
    let mut query = db.prepare(&sql)?;
    let rows = query.query_map(params_from_iter(values), |row| {
        Ok((row.get(0)?, Symbol { line: row.get(1)?, kind: row.get(2)?, name: row.get(3)?, scope: row.get(4)? }))
    })?;
    rows.collect()
}

/// The best few: a name that is a term first, then the rarer term, the more terms and the kind of symbol. None without an
/// index: the files are not read for them.
pub fn definitions_named(search: &Search, query: &str) -> Vec<Row> {
    let terms = terms(query);
    let index = if terms.is_empty() { None } else { search.indexes.of(search.ctx, search.source, search.root, false).ok() };
    let Some(found) = index.as_ref().and_then(|index| holding(index.db.as_ref()?, &terms).ok()) else { return Vec::new() };
    let mut flags = Flags::new();
    drop_legacy(&mut flags, search.root);
    let is_dropped = excluder(&flags);
    let mut hits: Vec<(String, Symbol, Vec<usize>)> = found
        .into_iter()
        .filter(|(path, _)| !is_dropped(path))
        .map(|(path, symbol)| {
            let words = words(&symbol.name);
            let matched: Vec<usize> = (0..terms.len()).filter(|at| words.contains(&terms[*at])).collect();
            (path, symbol, matched)
        })
        .filter(|(_, _, matched)| !matched.is_empty())
        .collect();
    let counts: Vec<usize> = (0..terms.len()).map(|at| hits.iter().filter(|(_, _, matched)| matched.contains(&at)).count()).collect();
    let rank = |(_, symbol, matched): &(String, Symbol, Vec<usize>)| {
        let is_other_name = !terms.contains(&symbol.name.to_lowercase());
        (is_other_name, matched.iter().map(|at| counts[*at]).min(), Reverse(matched.len()), sym::rank(&symbol.kind))
    };
    hits.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| by_name(&a.0, &b.0)).then(a.1.line.cmp(&b.1.line)));
    hits.into_iter().take(SHOWN).map(|(path, symbol, _)| sym::row(format!("{path}:{}", symbol.line), &symbol.kind, symbol.name, &symbol.scope)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_gives_each_term_once_and_a_name_its_words() {
        assert_eq!(terms("Road OR road-width AND a NOT x9y"), ["road", "width", "x9y"]);
        assert_eq!(words("RoadWidth_of2Lanes"), ["road", "width", "of2", "lanes"]);
    }
}
