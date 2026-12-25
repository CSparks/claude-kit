//! The terms of art a questionnaire uses that no sentence of the summary mentions (hooks/lib/question-terms.mjs): a
//! `code span`, or a word only a few of the project's decisions and tickets use.

use std::collections::HashSet;
use std::sync::OnceLock;

use hook_dispatch_rules::stems::{stem_words, stems};
use hook_dispatch_rules::store_docs::StoreDoc;
use hook_reply_rules::question_text::{list, whole};
use regex::Regex;
use kit_store::questions::stem_rarity::StemRarity;
use serde_json::Value;

const TERMS_SHOWN: usize = 6;
const DISTINCT_SHARE: f64 = 0.15;
const DISTINCT_MIN_DF: usize = 2;

static TAG: OnceLock<Regex> = OnceLock::new();
static SPAN: OnceLock<Regex> = OnceLock::new();

fn compiled(at: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    at.get_or_init(|| Regex::new(pattern).expect("fixed pattern"))
}

pub(crate) fn unexplained(prose: &str, questions: &Value, docs: &[StoreDoc]) -> Vec<String> {
    let joined = list(questions).iter().map(whole).collect::<Vec<_>>().join("\n");
    let text = compiled(&TAG, r"(?i)\[[a-z-]+:[^\]]*\]").replace_all(&joined, " ").into_owned();
    let lowered = prose.to_lowercase();
    let span = compiled(&SPAN, r"`([^`]{2,})`");
    let mut found: Vec<String> =
        span.captures_iter(&text).map(|c| c[1].to_string()).filter(|s| !lowered.contains(&s.to_lowercase())).collect();
    if !docs.is_empty() {
        let sets: Vec<HashSet<String>> = docs.iter().map(|d| stems(&format!("{} {}", d.doc.title, d.doc.text))).collect();
        let rarity = StemRarity::new(sets.iter(), DISTINCT_SHARE, DISTINCT_MIN_DF);
        let spoken = stems(prose);
        let rare = stem_words(&span.replace_all(&text, " ")).into_iter().filter(|(stem, _)| {
            sets.iter().any(|set| set.contains(stem)) && rarity.is_rare(stem) && !spoken.contains(stem)
        });
        found.extend(rare.map(|(_, word)| word));
    }
    let mut seen = HashSet::new();
    found.retain(|term| seen.insert(term.clone()));
    found.truncate(TERMS_SHOWN);
    found
}
