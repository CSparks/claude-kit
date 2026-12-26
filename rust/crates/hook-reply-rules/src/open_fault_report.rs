//! The sentences of a reply that name known faults still open (hooks/lib/open-fault-report.mjs).

use std::sync::LazyLock;

use crate::js::{fancy, regex, squash};
use crate::prose_ask::own_voice;

const FAULT_NOUN: &str = "(?:faults?|bugs?|defects?|regressions?|issues?|crash(?:es)?|freezes?|hangs?|panics?|glitch(?:es)?|breakages?|problems?)";
const FAULT_KIND: &str = "(?:(?:failing |red )?tests?|bugs?|faults?|tickets?|issues?|regressions?|defects?|failures?|crash(?:es)?|errors?)";
const STILL_OPEN: &str = r"(?i)\bnot (?:yet )?(?:fixed|resolved|repaired)\b|\bunfixed\b|\bunresolved\b|\bstill (?:open|broken|failing|crash\w*|freez\w*|hang\w*)\b|\bremains? open\b";
/// How far before "still open" a fault word or ticket id keeps the sentence a fault report.
const FAULT_SUBJECT_WINDOW: usize = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaultReport {
    pub sentence: String,
    pub phrase: String,
}

struct Patterns {
    fault: regex::Regex,
    still_open: regex::Regex,
    always_open: [regex::Regex; 2],
    open_beside_fault: regex::Regex,
    fixed: regex::Regex,
    open_thing: regex::Regex,
    stays_open: regex::Regex,
    fault_subject: regex::Regex,
    ticket_id: regex::Regex,
    not_a_report: [regex::Regex; 5],
    kebab_id: regex::Regex,
    sentence_break: fancy_regex::Regex,
}

static P: LazyLock<Patterns> = LazyLock::new(|| Patterns {
    fault: regex(&format!(r"(?i)\b{FAULT_NOUN}\b")),
    still_open: regex(STILL_OPEN),
    always_open: [regex(&format!(r"(?i)\b(?:known|open|outstanding|unfixed|unresolved|remaining)\s+(?:\w+\s+){{0,2}}?{FAULT_NOUN}\b")), regex(STILL_OPEN)],
    open_beside_fault: regex(r"(?i)\bremain(?:s|ing)?\b|\boutstanding\b|\bopen\b"),
    fixed: regex(r"(?i)\b(?:fixed|resolved|repaired|closed)\b"),
    open_thing: regex(r"(?i)\b(?:questionnaires?|questions?|decisions?|pull requests?|PRs?|prompts?|dialogs?|windows?|tabs?|sessions?|branch(?:es)?|polls?|ports?|connections?|discussions?|threads?|files?|designs?|mock-?ups?|pages?|links?|urls?|panels?|servers?|doors?|browsers?|previews?)\b[^.!?;]{0,30}\b(?:still|remains?) open\b"),
    stays_open: regex(r"(?i)\b(?:still|remains?) open\b"),
    fault_subject: regex(&format!(r"(?i)\b{FAULT_NOUN}\b|\b(?:failing|failed|red) tests?\b|\bfailures?\b|\berrors?\b|\btickets?\b")),
    ticket_id: regex(r"\b[A-Z]{2,}-[A-Z]\d+\b"),
    not_a_report: [
        regex(r"(?i)\b(?:the|this|that) (?:gate|hook|scanner|check|rule)\b|\b(?:it|which|that) (?:still |also |now |only )?(?:blocks|flags|catches|passes)\b"),
        regex(&format!(r"(?i)\ban? {FAULT_KIND}(?:\s*,\s*an? {FAULT_KIND})+\s*,?\s*(?:or|and)\s+an? {FAULT_KIND}\b")),
        regex(&format!(r"(?i)\b(?:no|zero|none|nothing|without|never|0)\s+(?:\w+\s+){{0,2}}?(?:{FAULT_NOUN}|open|outstanding|remain\w*)\b")),
        regex(r"(?i)\b(?:all|every|each)\s+(?:\w+\s+){0,2}?(?:fixed|resolved|closed)\b"),
        regex(r"(?i)\bopen[- ]faults?[- ](?:gate|check|hook|rule|report|scanner)\b|\bidle[- ]turn (?:gate|check)\b"),
    ],
    kebab_id: regex(r"\b[\w]+(?:-[\w]+){2,}\b"),
    sentence_break: fancy(r"(?<=[.!?;])\s+|\n+"),
});

/// A page, a tab or a server staying open is no fault, unless a fault word or ticket id sits just before.
fn thing_stays_open(sentence: &str) -> bool {
    let Some(thing) = P.open_thing.find(sentence) else {
        return false;
    };
    let end = thing.start() + P.stays_open.find(thing.as_str()).map_or(0, |m| m.start());
    let before = &sentence[..end];
    let from = before.char_indices().rev().nth(FAULT_SUBJECT_WINDOW - 1).map_or(0, |(at, _)| at);
    !P.fault_subject.is_match(&before[from..]) && !P.ticket_id.is_match(&before[from..])
}

fn phrase_of(sentence: &str) -> Option<String> {
    let bare = P.kebab_id.replace_all(sentence, " ");
    let fix_description = P.fixed.is_match(&bare) && !P.still_open.is_match(&bare);
    if fix_description || P.not_a_report.iter().any(|re| re.is_match(&bare)) || thing_stays_open(&bare) {
        return None;
    }
    if let Some(found) = P.always_open.iter().find_map(|re| re.find(&bare)) {
        return Some(found.as_str().to_string());
    }
    P.fault.is_match(&bare).then(|| P.open_beside_fault.find(&bare).map(|m| m.as_str().to_string())).flatten()
}

fn split_sentences(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut from = 0;
    for found in P.sentence_break.find_iter(text).filter_map(Result::ok) {
        parts.push(&text[from..found.start()]);
        from = found.end();
    }
    parts.push(&text[from..]);
    parts
}

static KNOWN_KIT_BUG: LazyLock<[regex::Regex; 3]> = LazyLock::new(|| {
    [
        // The kit bug named as known.
        regex(r"(?i)\bknown (?:claude-)?kit[- ](?:bug|misfire)|\bkit[- ](?:bug|misfire)\b[^.!?]{0,40}\b(?:is|was) (?:already )?known\b"),
        // Said to have nothing fixing it.
        regex(r"(?i)\bkit[- ](?:bug|misfire)\b.{0,80}\b(?:no fix (?:is )?(?:running|in progress|under way|agent)|not (?:yet )?being fixed|nobody is fixing)\b"),
        regex(r"(?i)\b(?:no|not a|not an already) known\b"),
    ]
});

/// The first sentence in the reply's own voice that names a kit bug as known, and whether it says no fix runs.
pub fn known_kit_bug(text: &str) -> Option<(String, bool)> {
    let own = own_voice(text);
    let found = split_sentences(&own).into_iter().map(squash).find_map(|sentence| {
        let [known, unfixed, denied] = &*KNOWN_KIT_BUG;
        let says_unfixed = unfixed.is_match(&sentence);
        (says_unfixed || (known.is_match(&sentence) && !denied.is_match(&sentence))).then_some((sentence, says_unfixed))
    });
    found
}

/// The sentences that say a fault is open, oldest first.
pub fn open_fault_reports(text: &str) -> Vec<FaultReport> {
    let own = own_voice(text);
    split_sentences(&own)
        .into_iter()
        .map(squash)
        .filter(|sentence| !sentence.is_empty())
        .filter_map(|sentence| phrase_of(&sentence).map(|phrase| FaultReport { sentence, phrase }))
        .collect()
}
