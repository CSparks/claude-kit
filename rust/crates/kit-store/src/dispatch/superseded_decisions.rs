//! Which decisions another decision replaced (hooks/lib/superseded-decisions.mjs). Only a whole decision is replaced,
//! and only by a bare id.

use std::collections::HashSet;
use std::sync::LazyLock;

use kit_base::ids::ID_CITE_SRC;
use kit_base::jstext;
use regex::Regex;

use super::JS_SPACE;
use crate::tickets::frontmatter::{field, frontmatter_block};

const RETIRED: [&str; 5] = ["superseded", "rejected", "retired", "reversed", "withdrawn"];
const SCOPE: &str = r"(?:[0-9]|clause|part|half|line|item|criterion)";

fn id_source() -> String {
    ID_CITE_SRC.replace(r"\d", "[0-9]")
}

struct Patterns {
    id: Regex,
    parenthesized: Regex,
    separator_in_parens: Regex,
    adjacent: fancy_regex::Regex,
    split: Regex,
    bare: Regex,
    phrase: Regex,
    scope_after: Regex,
    clause_ref: Regex,
    digits: Regex,
    supersed: Regex,
}

static PATTERNS: LazyLock<Patterns> = LazyLock::new(|| {
    let id = id_source();
    let s = format!("[{JS_SPACE}]");
    let regex = |p: String| Regex::new(&p).expect("fixed pattern");
    Patterns {
        id: regex(id.clone()),
        parenthesized: regex(r"\([^)]*\)".to_string()),
        separator_in_parens: regex(r"[,;/&]|(?i-u:\band\b)".to_string()),
        adjacent: fancy_regex::Regex::new(&format!("({id}){s}+(?={id})")).expect("fixed pattern"),
        split: regex(format!(r"{s}*(?:,|;|/|&|(?i-u:\band\b)){s}*")),
        bare: regex(format!("^({id})$")),
        phrase: regex(format!(r"(?i)(?-u:\b)supersed(?:es|ing){s}+((?:{id})(?:{s}*(?:,|/|and|&){s}*(?:{id}))*)")),
        scope_after: regex(format!(r"(?i)^{s}*(?:\({s}*{SCOPE}|{SCOPE}(?-u:\b))")),
        clause_ref: regex(format!(r"({id})(?:#([0-9]+)|{s}*(?:clause{s}*)?((?:\({s}*[0-9]+{s}*\){s}*)+)|{s}*\({s}*clause{s}*([0-9]+))")),
        digits: regex("[0-9]+".to_string()),
        supersed: regex(r"(?i)(?-u:\b)supersed".to_string()),
    }
});

/// True for a decision status that takes it out of force.
pub fn retired_status(status: &str) -> bool {
    RETIRED.contains(&jstext::trim(status).to_lowercase().as_str())
}

/// The ids a `supersedes:` value replaces whole.
pub fn whole_superseded_ids(value: &str) -> Vec<String> {
    let p = &*PATTERNS;
    let flat = p.parenthesized.replace_all(value, |c: &regex::Captures| p.separator_in_parens.replace_all(&c[0], " ").into_owned());
    // A match the engine gives up on leaves the text as it was.
    let listed = p.adjacent.try_replacen(&flat, 0, "${1}, ").map(|c| c.into_owned()).unwrap_or_else(|_| flat.to_string());
    p.split.split(&listed).filter_map(|item| p.bare.captures(jstext::trim(item)).map(|c| c[1].to_string())).collect()
}

/// The ids a "supersedes ..." phrase of a title or summary replaces whole.
fn whole_phrase_ids(text: &str) -> Vec<String> {
    let p = &*PATTERNS;
    let mut out = Vec::new();
    for phrase in p.phrase.captures_iter(text) {
        let mut ids: Vec<String> = p.id.find_iter(&phrase[1]).map(|m| m.as_str().to_string()).collect();
        let end = phrase.get(0).map_or(text.len(), |m| m.end());
        if p.scope_after.is_match(&text[end..]) {
            ids.pop();
        }
        out.extend(ids);
    }
    out
}

/// The decision ids some decision of `texts` (whole decision files) supersedes whole.
pub fn superseded_ids(texts: &[String]) -> HashSet<String> {
    let mut out = HashSet::new();
    for text in texts {
        let text = text.replace("\r\n", "\n");
        let meta = frontmatter_block(&text);
        out.extend(whole_superseded_ids(&field(meta, "supersedes")));
        for key in ["title", "summary"] {
            out.extend(whole_phrase_ids(&field(meta, key)));
        }
    }
    out
}

/// `(id, clause numbers)` of every clause the decisions of `texts` name as replaced, in first-named order.
pub type Clauses = Vec<(String, Vec<u64>)>;

fn add_clause_refs(found: &mut Clauses, text: &str) {
    let p = &*PATTERNS;
    for m in p.clause_ref.captures_iter(text) {
        let numbers: Vec<&str> = match (m.get(2), m.get(3), m.get(4)) {
            (Some(n), _, _) => vec![n.as_str()],
            (None, Some(list), _) => p.digits.find_iter(list.as_str()).map(|d| d.as_str()).collect(),
            (None, None, n) => n.map(|n| n.as_str()).into_iter().collect(),
        };
        let at = found.iter().position(|(id, _)| id == &m[1]).unwrap_or_else(|| {
            found.push((m[1].to_string(), Vec::new()));
            found.len() - 1
        });
        for number in numbers {
            let number = number.parse().unwrap_or(u64::MAX);
            if !found[at].1.contains(&number) {
                found[at].1.push(number);
            }
        }
    }
}

/// What the replacing lines say about clauses: `supersedes:`, `amends:`, and a title or summary from its "supersedes" on.
pub fn replaced_clauses(texts: &[String]) -> Clauses {
    let mut found = Clauses::new();
    for text in texts {
        let text = text.replace("\r\n", "\n");
        let meta = frontmatter_block(&text);
        for key in ["supersedes", "amends"] {
            add_clause_refs(&mut found, &field(meta, key));
        }
        for key in ["title", "summary"] {
            let value = field(meta, key);
            if let Some(from) = PATTERNS.supersed.find(&value) {
                add_clause_refs(&mut found, &value[from.start()..]);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_bare_ids_replace_whole() {
        assert_eq!(whole_superseded_ids("RDG-D071, KIT-D002 and KIT-D003"), ["RDG-D071", "KIT-D002", "KIT-D003"]);
        assert_eq!(whole_superseded_ids("KIT-D002 KIT-D003"), ["KIT-D002", "KIT-D003"]);
        assert_eq!(whole_superseded_ids("GG-D109 (2), KIT-D061 (the ui, row and x), KIT-D001"), ["KIT-D001"]);
    }

    #[test]
    fn a_scoped_last_id_of_a_phrase_stays_in_force() {
        assert_eq!(whole_phrase_ids("x (supersedes RDG-D071)"), ["RDG-D071"]);
        assert_eq!(whole_phrase_ids("superseding KIT-D001 and GG-D109 (2)"), ["KIT-D001"]);
        assert_eq!(whole_phrase_ids("supersedes GG-D109 clause 3"), Vec::<String>::new());
    }

    #[test]
    fn clause_numbers_are_collected_per_id() {
        let mut found = Clauses::new();
        add_clause_refs(&mut found, "GG-D109#2, GG-D109 (3) (4), KIT-D001 (clause 5), KIT-D002");
        assert_eq!(found, [("GG-D109".to_string(), vec![2, 3, 4]), ("KIT-D001".to_string(), vec![5])]);
    }

    #[test]
    fn whole_files_name_what_they_replace() {
        let texts = ["---\r\ntitle: New rule (supersedes KIT-D001)\r\nsupersedes: KIT-D002, KIT-D003 (2)\r\namends: KIT-D004#1\r\n---\r\nbody".to_string()];
        assert_eq!(superseded_ids(&texts), HashSet::from(["KIT-D001".to_string(), "KIT-D002".to_string()]));
        assert_eq!(replaced_clauses(&texts), [("KIT-D003".to_string(), vec![2]), ("KIT-D004".to_string(), vec![1])]);
    }

    #[test]
    fn retired_statuses() {
        assert!(retired_status(" Superseded "));
        assert!(!retired_status("accepted"));
    }
}
