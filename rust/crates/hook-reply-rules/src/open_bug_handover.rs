//! Whether a closing reply hands the maintainer something to try while a bug is open (hooks/lib/open-bug-handover.mjs).
//! A reply that hands nothing over needs no waiver, but must still tell him the bug is open.

use std::sync::LazyLock;

use kit_base::jstext;
use kit_store::questions::question_grounding::folded_stems;
use regex::Regex;

use crate::js::{pattern, regex};

pub const UAT_LEADS: &[&str] = &["To fly", "To try", "To look at", "UAT"];
const MIN_SHARED_WORDS: usize = 2;

/// The open bug a reply is judged against.
#[derive(Clone, Copy, Debug)]
pub struct Bug<'a> {
    pub id: &'a str,
    pub title: &'a str,
    /// The files the bug names that the landing touched.
    pub matched: &'a [String],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocking {
    /// The reply offers something to try: a waiver or a fix is needed.
    Handover,
    /// The reply hands nothing over and never says the bug is open.
    Unmentioned,
}

static UAT_LINE: LazyLock<Regex> = LazyLock::new(|| {
    regex(&format!(r"(?i)(?:^|\n)[ \t>*-]*(?:{})\b[^:\n]{{0,60}}:[*_`\s]*[^\s*_`]", UAT_LEADS.join("|")))
});

/// True when a line led by one of `UAT_LEADS` is followed by text (`UAT_LINE`).
pub fn has_uat_line(reply: &str) -> bool {
    UAT_LINE.is_match(reply)
}

/// "to try X", unless the words before it say there is nothing to try.
fn negated_to_try(before: &str) -> bool {
    let before = before.to_ascii_lowercase();
    ["nothing ", "nothing else ", "no ", "not "].iter().any(|lead| before.ends_with(lead))
}

/// Where each offer to try starts: every form in turn, each in text order.
fn offers(reply: &str) -> impl Iterator<Item = usize> + '_ {
    let step = pattern!(r"(?i)\bUAT\s*:\s*\S");
    let to_try = pattern!(r"(?i)\bto (?:try|fly|look at)\b");
    let you_can = pattern!(r"(?i)\b(?:you|he) (?:can|could|should) (?:try|open|run|click|drag)\b");
    let starts = |re: &'static Regex| re.find_iter(reply).map(|found| found.start());
    starts(&UAT_LINE)
        .chain(starts(step))
        .chain(starts(to_try).filter(|at| !negated_to_try(&reply[..*at])))
        .chain(starts(you_can))
}

/// True when the reply asks him to try anything.
pub fn offers_to_try(reply: &str) -> bool {
    offers(reply).next().is_some()
}

/// The reason of a `[no-test: <reason>]` tag, "" without one.
pub fn no_test_reason(reply: &str) -> String {
    let found = pattern!(r"(?i)\[no-?test:\s*([^\]\n]*)\]").captures(reply);
    found.map_or_else(String::new, |m| jstext::trim(&m[1]).to_string())
}

pub fn hands_nothing_over(reply: &str) -> bool {
    !no_test_reason(reply).is_empty() && !offers_to_try(reply)
}

/// The id with no word character or hyphen against either end.
fn cites(reply: &str, id: &str) -> bool {
    let free = |c: Option<char>| !c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    reply
        .char_indices()
        .any(|(at, _)| reply[at..].starts_with(id) && free(reply[..at].chars().next_back()) && free(reply[at + id.len()..].chars().next()))
}

/// True when the reply cites the bug's id or says what its title says.
pub fn names_bug(reply: &str, bug: &Bug) -> bool {
    if !bug.id.is_empty() && cites(reply, bug.id) {
        return true;
    }
    let wanted = folded_stems(bug.title);
    if wanted.is_empty() {
        return false;
    }
    let said = folded_stems(reply);
    wanted.iter().filter(|stem| said.contains(stem)).count() >= MIN_SHARED_WORDS.min(wanted.len())
}

fn sentence_from(text: &str) -> String {
    let text = text.trim_start_matches(jstext::is_space);
    let mut previous = None;
    for (at, c) in text.char_indices() {
        if c == '\n' || (matches!(previous, Some('.' | '!' | '?')) && jstext::is_space(c)) {
            return text[..at].to_string();
        }
        previous = Some(c);
    }
    text.to_string()
}

/// Each offer to try, as the sentence it opens.
pub fn offer_sentences(reply: &str) -> Vec<String> {
    offers(reply).map(|at| sentence_from(&reply[at..])).collect()
}

/// True when every offer names the kit's own web UI and shares no word with the landing.
pub fn offers_only_elsewhere(reply: &str, landing_text: &str) -> bool {
    let web_ui = pattern!(r"(?i)\bweb UI\b|(?:127\.0\.0\.1|localhost):\d{2,5}\b");
    let offers = offer_sentences(reply);
    let landing = folded_stems(landing_text);
    !offers.is_empty() && offers.iter().all(|o| web_ui.is_match(o) && !folded_stems(o).iter().any(|stem| landing.contains(stem)))
}

/// `None` when the reply may pass for that open bug.
pub fn still_blocking(reply: &str, bug: &Bug, landed_subjects: &str) -> Option<Blocking> {
    let landing = format!("{landed_subjects} {} {}", bug.title, bug.matched.join(" "));
    if offers_only_elsewhere(reply, &landing) {
        return None;
    }
    if !hands_nothing_over(reply) {
        return Some(Blocking::Handover);
    }
    (!names_bug(reply, bug)).then_some(Blocking::Unmentioned)
}
