//! Which red-test reports of a closing reply name a listed test (hooks/lib/red-by-design-match.mjs). The list is
//! `kit_store::questions::red_by_design::read_entries`. A sentence naming a listed test is exempt whatever else it says.

use kit_store::questions::red_by_design::RedEntry;

use crate::js::{pattern, sentences, squash};
use crate::prose_ask::own_voice;
use crate::red_test_report::RedReport;

const NOUN_REACH: u32 = 3;
const TEST_NOUNS: &str = "tests?|specs?|suites?|probes?|assertions?";

/// The text between spaces, lower-cased, every other character read as one space.
fn words(text: &str) -> String {
    let lower = text.to_lowercase();
    format!(" {} ", lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "))
}

fn stem_of(test: &str) -> String {
    let slashed = test.replace('\\', "/");
    let base = slashed.rsplit('/').next().unwrap_or("");
    let bare = pattern!(r"(?i)\.[a-z0-9]+$").replace(base, "");
    pattern!(r"(?i)\.(?:test|spec)$").replace(&bare, "").into_owned()
}

/// A snake_case or kebab-case stem written exactly, with no letter or digit against either end.
fn identifier(text: &str, stem: &str) -> bool {
    if !stem.contains(['_', '-']) {
        return false;
    }
    let (text, stem) = (text.to_lowercase(), stem.to_lowercase());
    let free = |c: Option<char>| !c.is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    text.char_indices()
        .any(|(at, _)| text[at..].starts_with(&stem) && free(text[..at].chars().next_back()) && free(text[at + stem.len()..].chars().next()))
}

/// The stem in words, followed within a few words by a test noun.
fn in_words(text: &str, stem: &str) -> bool {
    let source = format!("{}(?:[a-z0-9]+ ){{0,{NOUN_REACH}}}(?:{TEST_NOUNS}) ", regex::escape(&words(stem)));
    regex::Regex::new(&source).is_ok_and(|re| re.is_match(&words(text)))
}

/// True when `text` names a listed test.
pub fn names_listed_test(text: &str, entries: &[RedEntry]) -> bool {
    entries.iter().any(|entry| {
        let stem = stem_of(&entry.test);
        !stem.is_empty() && (identifier(text, &stem) || in_words(text, &stem))
    })
}

/// The report's sentences as the raw reply holds them, backticks opened.
fn opened_sentences(raw_text: &str, report: &RedReport) -> Vec<String> {
    let aligned: Vec<String> = sentences(raw_text)
        .into_iter()
        .filter(|s| squash(&own_voice(s)) == report.sentence)
        .map(|s| s.replace('`', " "))
        .collect();
    if aligned.is_empty() {
        vec![report.sentence.clone()]
    } else {
        aligned
    }
}

/// The reports that name no listed test.
pub fn unlisted_reports(reports: Vec<RedReport>, raw_text: &str, entries: &[RedEntry]) -> Vec<RedReport> {
    if entries.is_empty() {
        return reports;
    }
    reports.into_iter().filter(|report| !opened_sentences(raw_text, report).iter().any(|s| names_listed_test(s, entries))).collect()
}
