//! The two asks a list carries: a heading that names what waits on him over its items, and the exemption of a closing
//! UAT receipt that invites him to report what he sees.

use std::sync::LazyLock;

use kit_base::jstext;
use regex::Regex;

use super::{exempt, ProseAsk};
use crate::js::{pattern, regex, squash};
use crate::option_question::OptionQuestion;

const HEADING_WORDS: &[&str] = &[
    "waiting (?:on|for) (?:you|chris)",
    r"awaiting (?:your \w+|you)",
    r"needs? (?:your|chris'?s?) \w+(?:[- ]\w+)?",
    "needs? (?:a )?(?:decision|input|answer)s? from (?:you|chris)",
    "open for (?:you|chris)",
    "decisions?(?: needed)?(?: for| from) (?:you|chris)",
    "questions? for (?:you|chris)",
    "for (?:you|chris) to (?:decide|choose|pick|say|sign)",
    "(?:your|chris'?s?) (?:decisions?|call|calls|input|approval)",
    "actions? (?:needed )?from (?:you|chris)",
    "blocked on (?:you|chris)",
    r"pending (?:your|chris'?s?) \w+",
];

static HEADING: LazyLock<Regex> = LazyLock::new(|| {
    let words = HEADING_WORDS.join("|");
    regex(&format!(r"(?i)^(?:#{{1,6}}\s*)?(?:[*_]{{1,2}}\s*)?(?:{words})\s*:?\s*(?:[*_]{{1,2}})?\s*:?\s*$"))
});

pub(super) fn heading_asks(own: &str) -> Vec<ProseAsk> {
    let lines: Vec<&str> = own.split('\n').collect();
    let list_item = pattern!(r"^\s*(?:[-*•]|\d+[.)])\s+\S");
    let ask = |(i, line): (usize, &&str)| {
        if !HEADING.is_match(jstext::trim(line)) || exempt::descriptive(line) {
            return None;
        }
        let item = lines[i + 1..].iter().find(|l| !jstext::trim(l).is_empty())?;
        if !list_item.is_match(item) {
            return None;
        }
        let bare = pattern!(r"^#+\s*|[*_:]").replace_all(jstext::trim(line), "");
        let phrase = jstext::trim(&bare).to_string();
        let item = squash(&pattern!(r"^\s*(?:[-*•]|\d+[.)])\s+").replace(item, ""));
        Some(ProseAsk { sentence: format!("{phrase}: {item}"), phrase, hard: true, discussable: None })
    };
    lines.iter().enumerate().filter_map(ask).collect()
}

fn last_paragraph(text: &str) -> &str {
    pattern!(r"\n\s*\n").split(text).map(jstext::trim).filter(|p| !p.is_empty()).last().unwrap_or("")
}

fn offers_options(own: &str) -> bool {
    pattern!(
        r"(?im)^\s*(?:[-*•]\s*)?(?:\(?[A-H][).:]\s|[*_]*option\s+[A-H1-9]\b)|\b(?:I'?d (?:pick|go with|choose)|my (?:pick|recommendation)|I recommend|\(recommended\))"
    )
    .is_match(own)
}

/// A closing UAT receipt may end with an open invitation to report what he sees.
pub(super) fn uat_invitation_only(text: &str, own: &str, asks: &[ProseAsk], closing: Option<&OptionQuestion>) -> bool {
    if closing.is_some() || asks.is_empty() || offers_options(own) {
        return false;
    }
    let closing_own = squash(last_paragraph(own));
    let receipt = last_paragraph(text);
    let runs = pattern!(r"(?i)`[^`\n]+`|\b(?:run|launch|start|open|load)\b");
    let does = pattern!(
        r"(?i)\b(?:walk|climb|click|press|drive|fly|enter|look|watch|try|drag|scroll|play|type|select|zoom|turn|move|go|hold|tap|steer|place)\b"
    );
    let invitation = pattern!(r"(?i)\b(?:tell me|let me know)\s+(?:what|how|where|whether|if|anything)\b");
    runs.is_match(receipt)
        && does.is_match(receipt)
        && asks.iter().all(|m| !m.hard && invitation.is_match(&m.sentence) && closing_own.contains(&m.sentence))
}
