//! The sentences of a reply or a capture that report failing tests (hooks/lib/red-test-report.mjs).

use std::sync::LazyLock;

use fancy_regex::Regex as Lookaround;

use crate::js::{fancy, pattern, sentences, squash};
use crate::prose_ask::own_voice;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedReport {
    pub sentence: String,
    pub phrase: String,
}

static RED_PHRASES: LazyLock<Vec<Lookaround>> = LazyLock::new(|| {
    [
        r"(?i)\b[1-9]\d*\s*(?:(?:of|out of|/)\s*\d+\s+)?(?:\w+\s+)?(?:fail(?:ed|ing|s)?|red)\b",
        r"(?i)\b\d+\s*/\s*\d+\s+(?:\w+\s+)?(?:fail\w*|red)\b",
        r"(?i)\bfail\w*\s+\d+\s*(?:/|of|out of)\s*\d+",
        r"(?i)\b(?:fail(?!-)|failing|fails|failed|broken|red)\b",
        r"(?i)\bpre-?existing\b[^.!?]{0,20}\b(?:fail\w*|red|broken)\b|\b(?:fail\w*|red|broken)\b[^.!?]{0,20}\bpre-?existing\b",
        r"(?i)\btest failures?\b",
    ]
    .iter()
    .map(|source| fancy(source))
    .collect()
});

/// A description of a fix, a negated count, a conditional assertion or test-writing talk.
fn no_report(sentence: &str) -> bool {
    let fixed = pattern!(r"(?i)\b(?:fixed|fixes|repaired|resolved|green|no longer|stopped failing|now pass\w*|all pass\w*|passes now)\b");
    let still_red = pattern!(r"(?i)\bstill\b|\b(?:not|\w+n't|never|yet to be|un)\s*(?:\w+\s+)?(?:fixed|repaired|resolved|green)\b|\bnot (?:yet )?passing\b");
    (fixed.is_match(sentence) && !still_red.is_match(sentence))
        || [
            pattern!(r"(?i)\bred[- ]test[- ](?:gate|check|hook|rule|report)\b"),
            pattern!(r"(?i)\b(?:no|zero|none|nothing|without|never|not|0)\s+(?:\w+\s+){0,2}(?:fail\w*|red)\b"),
            pattern!(r"(?i)\b(?:write|wrote|writing|add|added|adding|watch|watched)\s+(?:the |a |an )?(?:failing|red)\b"),
            pattern!(r"(?i)\b(?:should|would|must|will|expected to|to) fail\b"),
            pattern!(r"(?i)\bfails?\s+(?:if|when|unless)\b"),
            pattern!(r"(?i)\bfail(?:s|ing)? first\b"),
            pattern!(r"(?i)\bfail\w*\s+without\s+(?:the|this|that|its|their|my|a)\s+(?:[\w-]+\s+){0,2}?(?:fix|change|patch)\b"),
            pattern!(r"(?i)\bnegative control\b"),
        ]
        .iter()
        .any(|re| re.is_match(sentence))
}

fn phrase_of(sentence: &str) -> Option<String> {
    let bare = pattern!(r"\b[\w]+(?:-[\w]+){2,}\b").replace_all(sentence, " ");
    RED_PHRASES.iter().find_map(|re| re.find(&bare).ok().flatten().map(|m| m.as_str().to_string()))
}

/// The sentences that name a test and say it fails, oldest first. `raw` reads a capture command as it is, quotes and
/// code included; a reply is read in its own voice.
pub fn red_test_reports(text: &str, raw: bool) -> Vec<RedReport> {
    if text.is_empty() {
        return Vec::new();
    }
    let test_noun = pattern!(
        r"(?i)\b(?:tests?|test files?|test suites?|suites?|specs?|assertions?|probes?)\b|\.test\.[a-z]+\b|\btests/|\btest_\w+|\b\w+_tests?\b|\bcargo test\b"
    );
    let body = if raw { text.to_string() } else { own_voice(text) };
    sentences(&body)
        .into_iter()
        .map(squash)
        .filter(|sentence| !sentence.is_empty() && test_noun.is_match(sentence) && !no_report(sentence))
        .filter_map(|sentence| phrase_of(&sentence).map(|phrase| RedReport { sentence, phrase }))
        .collect()
}

/// True when the reply says a fix agent already runs or the failure is already owned.
pub fn explains_fix(text: &str) -> bool {
    let own = own_voice(text);
    [
        pattern!(r"(?i)\b(?:fix|repair)\w*\s+agent\b[^.!?\n]*\b(?:running|dispatched|working|in flight|queued|on it|owns|already)\b"),
        pattern!(r"(?i)\b(?:already|currently)\s+(?:running|dispatched|being fixed|in flight|owned|has an? (?:fix|owner))\b"),
        pattern!(r"(?i)\b(?:being|is) (?:fixed|repaired)\b"),
        pattern!(r"(?i)\bagent\b[^.!?\n]*\b(?:is|are) (?:fixing|repairing)\b"),
    ]
    .iter()
    .any(|re| re.is_match(&own))
}
