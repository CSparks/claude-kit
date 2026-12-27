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

fn report_of(sentence: &str) -> Option<RedReport> {
    let test_noun = pattern!(
        r"(?i)\b(?:tests?|test files?|test suites?|suites?|specs?|assertions?|probes?)\b|\.test\.[a-z]+\b|\btests/|\btest_\w+|\b\w+_tests?\b|\bcargo test\b"
    );
    if !test_noun.is_match(sentence) || no_report(sentence) {
        return None;
    }
    phrase_of(sentence).map(|phrase| RedReport { sentence: sentence.to_string(), phrase })
}

/// Stated as done: neither denied, awaited nor red again.
fn is_settled(sentence: &str) -> bool {
    !pattern!(r"(?i)\b(?:not|never|still|yet|if|once|unless|until|when|will|would|should|could|can|must|to)\b|n['’]t\b|['’]ll\b").is_match(sentence)
        && phrase_of(sentence).is_none()
}

/// The sentence says the thing just spoken of was repaired.
fn is_repair(sentence: &str) -> bool {
    pattern!(
        r"(?i)\b(?:given|gave|applied)\s+(?:it|them|both)\s+(?:(?:the|a)\s+)?(?:\w+\s+)?(?:fix|repair)\b|\b(?:fixed|repaired)\s+(?:it|them|both)\b|\b(?:it|they)(?:['’]s|['’]re| is| are)?\s+(?:now\s+)?(?:fixed|repaired|now pass(?:es)?)\b"
    )
    .is_match(sentence)
        && is_settled(sentence)
}

fn says_it_passes(sentence: &str) -> bool {
    pattern!(r"(?i)\b(?:pass(?:es|ed)?|green)\b").is_match(sentence) && is_settled(sentence)
}

fn squashed_sentences(text: &str) -> Vec<String> {
    sentences(text).into_iter().map(squash).filter(|sentence| !sentence.is_empty()).collect()
}

/// The reports of one line of a reply. A repair said to pass answers the report it follows, "both" or "them" every
/// report before it on the line; the sentences between must go on about the test ("It ...").
fn unrepaired_on(line: &str) -> Vec<RedReport> {
    let mut open: Vec<RedReport> = Vec::new();
    let mut same_subject = false;
    let mut repaired = 0;
    for sentence in squashed_sentences(line) {
        if let Some(report) = report_of(&sentence) {
            open.push(report);
            (same_subject, repaired) = (true, 0);
            continue;
        }
        let repairs = is_repair(&sentence);
        same_subject = same_subject && (repairs || pattern!(r"(?i)^(?:it|they|both|that|this)\b").is_match(&sentence));
        if !same_subject {
            continue;
        }
        if repairs {
            repaired = if pattern!(r"(?i)\b(?:them|both|they)\b").is_match(&sentence) { open.len() } else { 1 };
        }
        if repaired > 0 && says_it_passes(&sentence) {
            open.truncate(open.len() - repaired);
            (same_subject, repaired) = (false, 0);
        }
    }
    open
}

/// The sentences that name a test and say it fails, oldest first, those a reply goes on to call repaired and passing left
/// out. `raw` reads a capture command as it is, quotes and code included; a reply is read in its own voice.
pub fn red_test_reports(text: &str, raw: bool) -> Vec<RedReport> {
    if raw {
        return squashed_sentences(text).iter().filter_map(|sentence| report_of(sentence)).collect();
    }
    own_voice(text).split('\n').flat_map(unrepaired_on).collect()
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
