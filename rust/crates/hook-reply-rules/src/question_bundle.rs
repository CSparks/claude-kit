//! An option label that bundles several decisions and the parts it hides (hooks/lib/question-bundle.mjs).

use std::collections::HashSet;

use hook_dispatch_rules::stems::stem_words;
use crate::js::pattern;
use kit_store::tickets::gate_tokens::BUNDLE_CHECKED;
use serde_json::Value;

use crate::question_text::{description, header, label, list, options, question, sentences};

const NUMBER_WORDS: [&str; 9] = ["two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
const FIRST_NUMBER_WORD: usize = 2;
const MIN_PARTS: usize = 2;
const MIN_WORD: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Bundle {
    pub header: String,
    pub label: String,
    /// The number the label states, 0 when none.
    pub count: usize,
    /// The label stands for the other options, not for a list in its description.
    pub of_siblings: bool,
    pub parts: Vec<String>,
}

fn clean_label(text: &str) -> String {
    pattern!(r"(?i)^\s*(?:\(Recommended\)\s*)?|\s*\(Recommended\)\s*$").replace_all(text, "").trim().to_string()
}

fn split(parts: impl Iterator<Item = String>) -> Vec<String> {
    let clean = |part: String| pattern!(r"(?i)^and\s+").replace(part.trim(), "").trim_end_matches(|c: char| c == '.' || c.is_whitespace()).to_string();
    parts.map(clean).filter(|part| !part.is_empty()).collect()
}

/// `(count, of_siblings)` when the label bundles.
fn bundle_label(text: &str) -> Option<(usize, bool)> {
    let bundle = pattern!(
        r"(?i)^(?:(?:accept|approve|take|choose|pick|select|apply|confirm|adopt|do|yes to|go with)\s+)?all(?:\s+(?:of\s+(above|the\s+above|them|these|those)|the\s+(above)|(two|three|four|five|six|seven|eight|nine|ten|[0-9]+))(?-u:\b)|\s*$|\s*[(:,;-])"
    );
    let cleaned = clean_label(text);
    let hit = bundle.captures(&cleaned)?;
    let count = hit.get(3).map_or(0, |n| {
        let word = n.as_str().to_ascii_lowercase();
        NUMBER_WORDS.iter().position(|w| *w == word).map_or_else(|| word.parse().unwrap_or(0), |at| at + FIRST_NUMBER_WORD)
    });
    Some((count, hit.get(1).is_some() || hit.get(2).is_some()))
}

fn described_parts(text: &str) -> Vec<String> {
    let by_mark = split(text.split(';').map(str::to_string));
    if by_mark.len() >= MIN_PARTS {
        return by_mark;
    }
    let by_word = split(pattern!(r"(?i),|(?-u:\b)and(?-u:\b)").split(text).map(str::to_string));
    if by_word.len() > by_mark.len() { by_word } else { by_mark }
}

/// Every bundling option, its parts read from the questionnaire alone.
pub fn bundled_options(questions: &Value) -> Vec<Bundle> {
    let mut found = Vec::new();
    for q in list(questions) {
        let name = Some(header(q)).filter(|h| !h.is_empty()).unwrap_or_else(|| question(q));
        for option in options(q) {
            let Some((count, of_siblings)) = bundle_label(label(option)) else { continue };
            let parts = if of_siblings {
                let others = options(q).iter().filter(|o| !std::ptr::eq(*o, option) && bundle_label(label(o)).is_none());
                others.map(|o| clean_label(label(o))).filter(|l| !l.is_empty()).collect()
            } else {
                described_parts(description(option))
            };
            found.push(Bundle { header: name.to_string(), label: clean_label(label(option)), count, of_siblings, parts });
        }
    }
    found
}

/// The bundles whose parts cannot be told apart: fewer than two, or fewer than the count.
pub fn bundle_shortfalls(bundles: Vec<Bundle>) -> Vec<Bundle> {
    bundles.into_iter().filter(|b| b.parts.len() < MIN_PARTS.max(b.count)).collect()
}

fn words_of(text: &str) -> HashSet<String> {
    let lower = text.to_lowercase();
    lower.split(|c: char| !c.is_ascii_lowercase()).filter(|w| w.len() >= MIN_WORD).map(str::to_string).collect()
}

fn part_named(part: &str, spoken: &[&str]) -> bool {
    let stems: Vec<String> = stem_words(part).into_iter().map(|(stem, _)| stem).collect();
    if !stems.is_empty() {
        let need = stems.len().div_ceil(2);
        return spoken.iter().any(|sentence| {
            let have: HashSet<String> = stem_words(sentence).into_iter().map(|(stem, _)| stem).collect();
            stems.iter().filter(|stem| have.contains(*stem)).count() >= need
        });
    }
    let words = words_of(part);
    !words.is_empty() && spoken.iter().any(|sentence| words.is_subset(&words_of(sentence)))
}

/// The parts no sentence of the summary names.
pub fn unnamed_parts(bundle: &Bundle, prose: &str) -> Vec<String> {
    let spoken: Vec<&str> = sentences(prose, false, false).into_iter().filter(|s| !s.is_empty()).collect();
    bundle.parts.iter().filter(|part| !part_named(part, &spoken)).cloned().collect()
}

pub fn has_bundle_checked(text: &str) -> bool {
    BUNDLE_CHECKED.is_in(text)
}
