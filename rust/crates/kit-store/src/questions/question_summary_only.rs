//! The text in the message carrying a questionnaire holds only what that questionnaire decides
//! (hooks/lib/question-summary-only.mjs): a sentence reporting on Claude's own work there is refused.

use std::sync::LazyLock;

use kit_base::jstext;
use regex::Regex;

use super::js;
use crate::js::pattern;

const SHOWN_UNITS: usize = 160;

fn report_patterns() -> [&'static Regex; 10] {
    [
        pattern!(r"(?i)\b(?:was|were|got|has been|had been|been)\s+(?:refused|blocked|rejected)\b"),
        pattern!(r"(?i)\b(?:gate|hook|check)s?\s+(?:refused|blocked|stopped|rejected)\b"),
        pattern!(r"(?i)\bbefore it reached (?:you|Chris|him)\b"),
        pattern!(r"(?i)\b(?:slip|mistake|failure|error)s?\s+(?:of mine|on my (?:side|part))\b"),
        pattern!(r"(?i)\bmy (?:own )?(?:process )?(?:slip|mistake|process failure)\b"),
        pattern!(r"(?i)\bprocess slip\b"),
        pattern!(r"\b(?:PROCESS FAILURE|KIT BUG|KNOWN KIT BUG|GATE TOO STRICT)\b"),
        pattern!(r"(?i)\b(?:gate too strict|block triage)\b"),
        pattern!(r"(?i)\b(?:filed|ticketed|captured|logged)\b[^.]{0,40}\bkit bug\b"),
        pattern!(r"(?i)\bkit bug\b[^.]{0,30}\b(?:filed|ticketed|dispatched)\b"),
    ]
}

static SHA: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    // The lookarounds are JavaScript's ASCII `\b` around a run of hex digits.
    fancy_regex::Regex::new(r"(?<![0-9A-Za-z_])(?=[0-9a-f]*[0-9])(?=[0-9a-f]*[a-f])[0-9a-f]{7,40}(?![0-9A-Za-z_])").expect("a constant pattern compiles")
});

/// `text.split(/(?<=[.!?])\s+|\n+/)`, each trimmed, empty ones dropped.
fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut previous = None;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let after_stop = jstext::is_space(c) && matches!(previous, Some('.' | '!' | '?'));
        previous = Some(c);
        if !after_stop && c != '\n' {
            continue;
        }
        let mut end = at + c.len_utf8();
        while let Some(&(next_at, next)) = chars.peek() {
            if !(if after_stop { jstext::is_space(next) } else { next == '\n' }) {
                break;
            }
            previous = Some(next);
            end = next_at + next.len_utf8();
            chars.next();
        }
        out.push(&text[start..at]);
        start = end;
    }
    out.push(&text[start..]);
    out.into_iter().map(jstext::trim).filter(|s| !s.is_empty()).collect()
}

fn reports(sentence: &str) -> bool {
    // A sha beside a landing verb is a receipt; one cited as evidence is about the decision.
    let landing = pattern!(r"(?i)\b(?:committed|landed|pushed|published|merged)\b");
    report_patterns().iter().any(|re| re.is_match(sentence)) || (SHA.is_match(sentence).unwrap_or(false) && landing.is_match(sentence))
}

/// The sentences of `text` that report on the work instead of the decision, clipped.
pub fn off_topic_lines(text: &str) -> Vec<String> {
    sentences(text)
        .into_iter()
        .filter(|s| reports(s))
        .map(|s| if js::utf16_len(s) > SHOWN_UNITS { format!("{}…", js::utf16_prefix(s, SHOWN_UNITS - 1)) } else { s.to_string() })
        .collect()
}

pub const SUMMARY_ONLY_RULE: &str = "the message carrying a questionnaire holds only what is decided, what each option does and costs, and the recommendation (KIT-D204): no block triage, refusal or process-slip note, hook or gate report, kit bug, landing receipt or status of other work; an owed triage or receipt goes in the first reply after the dialog";

fn quoted(lines: &[String]) -> impl Iterator<Item = String> + '_ {
    lines.iter().map(|s| format!("  - \"{s}\""))
}

/// The after-the-call report: the questionnaire already reached the maintainer with these sentences in its message.
pub fn summary_only_audit_message(lines: &[String], filing_note: &str) -> String {
    let mut out = vec![format!("PROCESS FAILURE. Question-summary-only audit (KIT-D204): the message carrying the questionnaire reported on the work, not only the decision: {SUMMARY_ONLY_RULE}.")];
    out.extend(quoted(lines));
    out.push("Do not repeat it above any questionnaire; if the report is still owed, give it in the first reply after his answer.".to_string());
    if !filing_note.is_empty() {
        out.push(filing_note.to_string());
    }
    out.join("\n")
}

/// The refusal text for a summary, "" when every sentence is about the decision.
pub fn summary_only_problem(text: &str) -> String {
    let found = off_topic_lines(text);
    if found.is_empty() {
        return String::new();
    }
    let mut out = vec![format!("The summary reports on the work instead of the decision: {SUMMARY_ONLY_RULE}.")];
    out.extend(quoted(&found));
    out.push("Fix: delete those sentences from the summary (the draft \"summary\" and the text above the call) and resend with the decision summary and nothing else.".to_string());
    out.join("\n")
}
