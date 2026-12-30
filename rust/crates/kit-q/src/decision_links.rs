//! What later decisions did to an earlier one: replaced it whole, or replaced one clause
//! (scripts/contract-rules/superseded-citations.mjs, scripts/decision-amends.mjs).

use std::sync::LazyLock;

use kit_base::{jstext, local_files};
use kit_store::dispatch::superseded_decisions::whole_superseded_ids;
use kit_store::tickets::frontmatter::{field, frontmatter_block};
use regex::Regex;

use crate::ctx::join;
use crate::index::parallel;

const VOID: [&str; 3] = ["rejected", "withdrawn", "retired"];
static DECISION_FILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-D[0-9]+.*\.md$").expect("a pattern of this crate compiles"));
static AMENDED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([A-Z][A-Za-z0-9]*-D[0-9]+)(?:#([0-9]+))?").expect("a pattern of this crate compiles"));

/// The decisions that replaced one decision, in the order of their files.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Links {
    pub superseded_by: Vec<String>,
    /// Each with the number of the clause it replaced, empty when it names none.
    pub amended_by: Vec<(String, String)>,
}

impl Links {
    fn read(&mut self, id: &str, text: &str) {
        let front = frontmatter_block(text);
        let by = field(front, "id");
        if by.is_empty() || VOID.contains(&jstext::trim(&field(front, "status"))) {
            return;
        }
        let whole = whole_superseded_ids(&field(front, "supersedes"));
        self.superseded_by.extend(whole.iter().filter(|other| *other == id).map(|_| by.clone()));
        let amends = field(front, "amends");
        let clauses = AMENDED.captures_iter(&amends).filter(|found| &found[1] == id);
        self.amended_by.extend(clauses.map(|found| (by.clone(), found.get(2).map_or_else(String::new, |clause| clause.as_str().to_string()))));
    }
}

/// What the decisions of a store did to decision `id`.
pub fn links(ai_dir: &str, id: &str) -> Links {
    let dir = join(&[ai_dir, "decisions"]);
    let names = local_files::entries(&dir).into_iter().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned());
    let files: Vec<String> = names.filter(|name| DECISION_FILE.is_match(name)).map(|name| join(&[&dir, &name])).collect();
    let mut found = Links::default();
    for bytes in parallel::map(&files, |file| local_files::read(file)).into_iter().flatten() {
        found.read(id, &String::from_utf8_lossy(&bytes));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_replacement_and_a_replaced_clause_are_told_apart() {
        let mut found = Links::default();
        found.read("KIT-D001", "---\nid: KIT-D002\nsupersedes: KIT-D001, KIT-D009\n---\n");
        found.read("KIT-D001", "---\nid: KIT-D003\nsupersedes: KIT-D001 (clause 2)\namends: KIT-D001#2 KIT-D001\n---\n");
        found.read("KIT-D001", "---\nid: KIT-D004\nstatus: rejected\nsupersedes: KIT-D001\n---\n");
        let pair = |by: &str, clause: &str| (by.to_string(), clause.to_string());
        assert_eq!(found, Links { superseded_by: vec!["KIT-D002".into()], amended_by: vec![pair("KIT-D003", "2"), pair("KIT-D003", "")] });
    }
}
