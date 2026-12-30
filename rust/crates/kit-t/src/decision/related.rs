//! The earlier decisions a draft may repeat: by its title (scripts/t-decide-dedup.mjs), and by a clause of its **Decision:**
//! paragraph (scripts/t-decide-restate.mjs), which the matcher of the question gate judges.

use std::collections::HashSet;

use hook_dispatch_rules::question_clause_grounding::{clause_matches, decision_clauses, index_clauses, ClauseMatch, CLAUSE_BAR};
use hook_dispatch_rules::store_docs::store_docs;
use kit_base::ids::ID_CITE_SRC;
use kit_base::jspath::{self, Style};
use kit_base::jstext::number_text;
use kit_store::cache::similar::similar;
use kit_store::cache::Unavailable;
use kit_store::dispatch::question_checks::{GROUNDED_CLAUSE_SCORE, GROUNDED_CLAUSE_SHOWN};
use kit_store::questions::js::utf16_prefix;
use kit_store::questions::question_grounding::option_stems;
use kit_store::tickets::js_text::locale_compare;

use super::words::{common, subject, Words};
use super::{folder, names, STORE};
use crate::item_file::read;
use crate::pattern::pattern;
use crate::{key_of, Task};

/// A title that scores this much and shares this many subject words is worth reading.
const RELATED_SCORE: f64 = 15.0;
const RELATED_WORDS: usize = 2;
/// It is likely the same ruling at this score, with this many subject words shared, of which some are not common in the store.
const SAME_SCORE: f64 = 35.0;
const SAME_WORDS: usize = 3;
const SAME_RARE_WORDS: usize = 2;
const LISTED: usize = 5;
const TITLE_UNITS: usize = 90;

/// An earlier decision with a title like the draft's.
pub struct Related {
    pub id: String,
    title: String,
    pub is_same: bool,
}

fn store_titles(root: &str) -> Vec<String> {
    let folder = folder(root);
    let files = names(&folder).unwrap_or_default().into_iter().filter(|name| name.ends_with(".md"));
    let title = |file: String| {
        let text = read(&jspath::join(Style::native(), &[&folder, &file])).unwrap_or_default();
        pattern!(r"(?m)^title:[ \t]*([^\n\r\x{2028}\x{2029}]+)").captures(&text).map_or_else(String::new, |found| found[1].to_string())
    };
    files.map(title).collect()
}

/// The decisions of the store with a title like `title`, best first. A database that does not answer names none.
pub fn related(task: &Task, title: &str) -> Vec<Related> {
    let key = key_of(&task.root);
    let scopes: Vec<&str> = Some(key.as_str()).filter(|key| !key.is_empty()).into_iter().collect();
    let mut hits = similar(&task.call.env, STORE, &scopes, title).unwrap_or_default();
    hits.retain(|hit| hit.score >= RELATED_SCORE && !pattern!(r"(?i)supersed|reject|retired").is_match(&hit.status));
    let (none, common) = (Words::new(), common(&store_titles(&task.root)));
    let shared = |other: &str, without: &Words| subject(title, without).intersection(&subject(other, without)).count();
    let judged = hits.into_iter().filter_map(|hit| {
        let words = shared(&hit.title, &none);
        let is_same = hit.score >= SAME_SCORE && words >= SAME_WORDS && shared(&hit.title, &common) >= SAME_RARE_WORDS;
        (words >= RELATED_WORDS).then_some(Related { id: hit.id, title: hit.title, is_same })
    });
    judged.take(LISTED).collect()
}

/// The lines that name them.
pub fn listed(related: &[Related]) -> Vec<String> {
    let head = (!related.is_empty()).then(|| "t decide: earlier decisions that look related (read them: q show <id>):".to_string());
    let line = |one: &Related| format!("  {}{} {}", one.id, if one.is_same { " [near-duplicate]" } else { "" }, one.title);
    head.into_iter().chain(related.iter().map(line)).collect()
}

/// The refusal of a draft that says the same as decisions it does not name.
pub fn same_refusal(title: &str, same: &[&str]) -> String {
    [
        format!("t decide: refusing — {} look(s) like the same ruling as \"{title}\".", same.join(", ")),
        "Same ruling: it is already recorded; build it or revise it (t revise <id>) instead of recording it again.".to_string(),
        "It replaces or sharpens an earlier one: re-run with --supersedes <id> (or supersedes: in the draft).".to_string(),
        "Genuinely different: re-run with --not-dup <id,...> naming the decisions you read.".to_string(),
    ]
    .join("\n")
}

/// A clause of the draft and the ruled one it says again.
pub struct Restated {
    yours: String,
    ruled: ClauseMatch,
}

/// The decisions the draft restates and does not name, best first. The database has to be level with the store.
pub fn restated(task: &Task, draft: &str, addressed: &[String]) -> Result<Vec<Restated>, Unavailable> {
    if pattern!(r"(?i)\[restates-ok:\s*[^\]\s][^\]]*\]").is_match(draft) {
        return Ok(Vec::new());
    }
    let cited = kit_store::js::regex(ID_CITE_SRC);
    let named: HashSet<&str> = cited.find_iter(draft).map(|id| id.as_str()).chain(addressed.iter().map(String::as_str)).collect();
    let index = index_clauses(&store_docs(&task.call.env, &task.root)?, option_stems);
    let mut best: Vec<Restated> = Vec::new();
    for yours in decision_clauses(draft) {
        for ruled in clause_matches(&yours, &index, CLAUSE_BAR).into_iter().filter(|ruled| !named.contains(ruled.id.as_str())) {
            let found = Restated { yours: yours.clone(), ruled };
            match best.iter_mut().find(|held| held.ruled.id == found.ruled.id) {
                Some(held) if found.ruled.score > held.ruled.score => *held = found,
                Some(_) => {}
                None => best.push(found),
            }
        }
    }
    best.sort_by(|a, b| b.ruled.score.total_cmp(&a.ruled.score).then_with(|| locale_compare(&b.ruled.id, &a.ruled.id)));
    Ok(best)
}

pub fn restated_refusal(restated: &[Restated]) -> String {
    let shown = |Restated { yours, ruled }: &Restated| {
        let (title, clause, yours) = (utf16_prefix(&ruled.title, TITLE_UNITS), utf16_prefix(&ruled.clause, GROUNDED_CLAUSE_SHOWN), utf16_prefix(yours, GROUNDED_CLAUSE_SHOWN));
        let (score, bar) = (number_text(ruled.score), number_text(GROUNDED_CLAUSE_SCORE));
        format!("  {} \"{title}\"\n    ruled:  \"{clause}\"\n    yours:  \"{yours}\"\n    score {score} (blocks at {bar}), rare stems: {}", ruled.id, ruled.rare.join(", "))
    };
    let what = if restated.len() == 1 { "an existing decision" } else { "existing decisions" };
    let mut lines = vec![format!("t decide: refusing, the Decision restates {what}:")];
    lines.extend(restated.iter().map(shown));
    lines.push("Read it (q show <id>), then: cite the id in the draft (**Relates:** / **Amends:** line or the body), add [amends: <id>] to change it,".to_string());
    lines.push("run t revise <id> to sharpen it, or add [restates-ok: <why>] when the restatement is deliberate.".to_string());
    lines.join("\n")
}
