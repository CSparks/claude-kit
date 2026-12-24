//! What makes a sentence that holds an asking phrase no ask: a negation, a name of a panel or column, the past tense,
//! a relayed notice.

use std::sync::LazyLock;

use fancy_regex::Regex as Lookaround;
use regex::{Match, Regex};

use crate::js::{fancy, lookaround, pattern, regex};

const STATUS_NAME: &str = "(?:To ?do|In progress|In review|Doing|Done|Review|Backlog|Blocked|Up next|Ready|Open|Closed|Inbox|Questions|Mentions)";
const LIST_JOIN: &str = r",\s*(?:(?:and|or)\s+)?";
const LABEL_END: &str = r"(?=$|\s+[a-z]|[).,;])";

/// A wait phrase is not an ask when a negation governs it in its own clause.
pub(super) fn negated_before(sentence: &str, at: usize) -> bool {
    let clause_break = pattern!(r"(?i)[,;:—–]|\s-\s|\b(?:but|however|yet|although|though)\b");
    let start = clause_break.find_iter(&sentence[..at]).last().map_or(0, |last| last.end());
    let prefix = &sentence[start..at];
    pattern!(r"(?i)\b(?:nothing|nobody|no one|none|neither|nor|no)\b").is_match(prefix)
        || pattern!(r"(?i)(?:\b(?:not|never|no longer)|n't)\s+(?:\w+\s+){0,2}$").is_match(prefix)
}

/// A phrase bordered by a pipe is one name in an "A | B | C" list.
pub(super) fn pipe_listed(sentence: &str, found: &Match) -> bool {
    pattern!(r"\|\s*$").is_match(&sentence[..found.start()]) || pattern!(r"^\s*\|").is_match(&sentence[found.end()..])
}

static STATUS_BEFORE: LazyLock<Regex> = LazyLock::new(|| regex(&format!(r"\b{STATUS_NAME}{LIST_JOIN}$")));
static STATUS_AFTER: LazyLock<Regex> = LazyLock::new(|| regex(&format!(r"^{LIST_JOIN}{STATUS_NAME}\b")));
/// A label in bold or underscores, and one in single quotes: what stands before the phrase and what follows it.
static LABEL_WRAPS: LazyLock<[(Regex, Lookaround); 2]> = LazyLock::new(|| {
    [
        (regex(r"[*_]+$"), fancy(&format!("^[*_]+{LABEL_END}"))),
        (regex(r"['‘]$"), fancy(&format!("^['’]{LABEL_END}"))),
    ]
});

fn wrapped_label(before: &str, after: &str) -> bool {
    LABEL_WRAPS.iter().any(|(open, close)| open.is_match(before) && close.is_match(after).unwrap_or(false))
}

/// A capitalised "Waiting on you" used as the name of a panel, column or status.
pub(super) fn panel_named(sentence: &str, found: &Match) -> bool {
    let (before, after) = (&sentence[..found.start()], &sentence[found.end()..]);
    if pattern!(r"(?i)^(?:waiting|awaiting)\b").is_match(found.as_str()) && wrapped_label(before, after) {
        return true;
    }
    if !pattern!(r"^(?:W|Aw)(?:aiting)\b").is_match(found.as_str()) || pattern!(r"(?i)^\s+to\b").is_match(after) {
        return false;
    }
    pattern!(r"(?i)\b(?:with|the|a|an|under|above|below|into|plus|shows?|showing|called|named|labell?ed)\s+$").is_match(before)
        || STATUS_BEFORE.is_match(before)
        || STATUS_AFTER.is_match(after)
        || pattern!(r"(?i)^\s+(?:panel|column|tab|section|first|last|count|badge|list|card|group|header|heading|row|bucket|lane|pane)s?\b")
            .is_match(after)
        || pattern!(r"^\s+(?:is|are|was|were|stays|remains|comes|sits|shows|reads|has|gets|looks|appears)\b").is_match(after)
}

/// A sentence in the past tense or one that negates the ask. One that says work is still parked never is.
pub(super) fn descriptive(sentence: &str) -> bool {
    let still_waiting = pattern!(
        r"(?i)\b(?:is|are|am|remains?|stays?) (?:\w+ )?(?:paused|waiting|stopped|halted|blocked|on hold|held)\b|\bnothing (?:runs|ships|moves|happens|starts)\b|\buntil (?:then|you)\b|\bstill (?:waiting|needs?|pending)\b"
    );
    !still_waiting.is_match(sentence)
        && (pattern!(r"(?i)\b(?:was|were|had been|been) (?:\w+ )?(?:waiting|awaiting)\b").is_match(sentence)
            || pattern!(r"(?i)\bwaited (?:on|for)\b").is_match(sentence)
            || pattern!(r"(?i)\b(?:didn'?t|did not|doesn'?t|does not|don'?t|do not|never|not) (?:\w+ )?(?:want|need) me to\b").is_match(sentence)
            || pattern!(r"(?i)\b(?:you|chris|he|she|they|the maintainer) (?:said|told|asked|wrote|wanted|decided|waited|let)\b").is_match(sentence))
}

/// The kit's own machinery asked in the past tense and the next sentence says the work went on.
pub(super) fn relayed_notice(sentence: &str, next: Option<&str>) -> bool {
    let machinery_asked = pattern!(
        r"(?i)^(?:the |a |this |that )?(?:[a-z-]+ )?(?:kit|hook|gate|harness|broker|checker|linter)\s+(?:asked|wanted|required|said|told|needed|demanded|insisted|expected)\b"
    );
    let parked = pattern!(r"(?i);|[—–]|\b(?:until|unless|still|pending|paused|halted|stopped|held|blocked|wait|waiting|tell me|let me know)\b");
    if !machinery_asked.is_match(sentence) || parked.is_match(&pattern!(r"(?i)\bto wait\b").replace(sentence, "")) {
        return false;
    }
    let went_on = lookaround!(
        r"(?i)\b(?:I|we) (?:had (?!to\b)|let |kept |went |carried |continued|proceeded|resumed|ran |dispatched|started|finished|made |took |applied|committed|built|wrote)"
    );
    next.is_some_and(|next| went_on.is_match(next).unwrap_or(false) && !parked.is_match(next))
}
