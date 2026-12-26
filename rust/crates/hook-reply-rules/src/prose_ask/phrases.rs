//! The phrases that ask him, and the test of one sentence for them.

use std::sync::LazyLock;

use regex::{Match, Regex};

use super::exempt;
use crate::js::{lookaround, pattern, regex};

const OWNER: &str = r"(?:your|chris'?s?|his|the maintainer'?s)";

/// What a matched phrase needs beyond the common exemptions.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain,
    /// Names a need of his: inside a relative clause it describes.
    Need,
    /// "tell me" in a conditional report-back asks nothing.
    TellMe,
    /// The first group is the phrase; what stands before it only shows the sentence addresses him.
    Addressed,
}

type Phrase = (Regex, Kind);

fn phrase(source: &str, kind: Kind) -> Phrase {
    (regex(&format!("(?i){source}")), kind)
}

fn owner_call() -> Phrase {
    phrase(&format!(r"\b{OWNER} call\b"), Kind::Need)
}

/// Phrases that say work waits on him.
static HARD: LazyLock<Vec<Phrase>> = LazyLock::new(|| {
    vec![
        phrase(r"\b(?:waiting|awaiting) (?:on |for )?(?:you|your|chris)\b", Kind::Plain),
        owner_call(),
        phrase(&format!(r"^[\s#>*_\-•\d.)]*{OWNER} calls?\b\s*(?:[:,—–-]|$)"), Kind::Plain),
        phrase(r"\byours to (?:decide|choose|pick|call|say|sign)\b", Kind::Plain),
        phrase(r"\bpending (?:your|chris'?s?) (?:decisions?|calls?|input|approval|answer|go-ahead|sign-?off|say)\b", Kind::Plain),
        phrase(r"\bup to (?:you|chris)\b", Kind::Plain),
        phrase(r"\bfor (?:you|chris) to (?:decide|choose|pick|say|call|sign)\b", Kind::Plain),
        phrase(r"\bopen for (?:you|chris)\b", Kind::Plain),
        phrase(r"\bwhich (?:one )?is it\b", Kind::Plain),
    ]
});

/// A hedged hand-back: the ask in a conditional.
fn conditional_offers() -> Vec<Phrase> {
    let wish = r"(?:meant|want|wish|prefer|would (?:like|rather|prefer)|'d (?:like|rather|prefer)|need)";
    let hand_back = r"(?:just |please |simply )?(?:say|reply|respond|ping|message|flag|shout|holler|send)\b";
    // A bare "just say" asks him only as a request: at the head of a clause or after "you can", "please".
    let request_lead = r"(?:^|[,;:—–]\s*|\s-\s|\b(?:and|or|then|so|please|feel free to|you (?:can|could|may|might|should|'d))\s+)";
    [
        format!(r"\bif you {wish}\b[^.?!\n]*?[,;]?\s*{hand_back}"),
        format!(r"{request_lead}(?:just|simply) {hand_back}"),
        r"\bI (?:can|could|will|would|'ll)\b[^.?!\n]*\bif you (?:want|wish|like|prefer|'d like)\b".to_string(),
        format!(r"\bif you {wish}\b[^.?!\n]*?,\s*I (?:can|could|will|would|'ll)\b"),
    ]
    .iter()
    .map(|source| phrase(source, Kind::Plain))
    .collect()
}

/// "When it is done, report here to resume": an order to him to come back. The same verbs after a subject describe.
fn report_backs() -> Phrase {
    // The head of the sentence or of a clause that follows a condition, or words said to him.
    let lead = r"(?:^[\s#>*_\-•\d.)]*|[.;:—–]\s*|^(?:when|once|after|as soon as|if|to)\b[^,]*,\s*|^(?:wait|run|try|open|test)\b[^.;]*\band\s+|\bplease\s+|\byou (?:can |could |may |should )?)";
    let softener = r"(?:(?:then|just|please|simply)\s+)*";
    let verb = r"(?:report|reply|respond|ping|message|write|come)";
    let target = r"(?:back(?: here| to me)?|here|me(?: here)?|to me)";
    // A label such as "Report here: <path>" names a file.
    let tail = r"(?:\s*$|[.!?,]|\s+(?:to|when|once|and|if|after)\b)";
    phrase(&format!(r"{lead}{softener}({verb} {target}|check back(?: here)?){tail}"), Kind::Addressed)
}

static SOFT: LazyLock<Vec<Phrase>> = LazyLock::new(|| {
    let mut list = vec![
        phrase(r"\bneeds? (?:your|chris'?s?) (?:say|call|go|go-ahead|approval|decision|input|answer|ok|sign-?off)\b", Kind::Need),
        phrase(r"\bneed (?:\w+ )?from (?:you|chris)\b", Kind::Plain),
        phrase(r"\b(?:your|chris'?s?) (?:approval|go-ahead|sign-?off)\b", Kind::Need),
        phrase(r"\b(?:want me to|do you want|should I|shall I|would you like me to)\b", Kind::Plain),
        phrase(r"\blet me know\b", Kind::Plain),
        phrase(r"\bonce you (?:sign|approve|say|confirm)\b", Kind::Plain),
        phrase(r"\bsay the word\b", Kind::Plain),
        phrase(r"\btell me\b", Kind::TellMe),
        phrase(r"\bsay so if you (?:want|prefer|would like)\b", Kind::Plain),
    ];
    list.extend(conditional_offers());
    list.push(report_backs());
    list
});

fn in_relative_clause(sentence: &str, at: usize) -> bool {
    const NOT_A_NOUN: &[&str] = &["is", "are", "was", "were", "be", "if", "so", "see", "say", "mean", "means", "like"];
    pattern!(r"(?i)(\w+)[\s,]+(?:that|which)\s+(?:\w+\s+){0,2}$")
        .captures(&sentence[..at])
        .is_some_and(|lead| !NOT_A_NOUN.contains(&lead[1].to_lowercase().as_str()))
}

/// "An agent ran the suites without your approval" reports a past act: the clause before "without" holds a past-tense
/// verb and nothing that makes it open (a modal or a negation).
fn past_act_without_him(sentence: &str, at: usize) -> bool {
    let Some(before) = sentence[..at].trim_end().strip_suffix("without") else { return false };
    let clause = before.rsplit([';', ':']).next().unwrap_or(before);
    pattern!(r"(?i)\b(?:\w{2,}ed|ran|did|went|made|took|began|sent|built|wrote|put|set|cut|left)\b").is_match(clause)
        && !pattern!(r"(?i)\b(?:can|could|will|would|should|shall|may|might|must|cannot|not)\b|n't\b").is_match(clause)
        && !pattern!(r"(?i)\b(?:is|are|am|be|being|been|stays?|remains?|keeps?|gets?|sits?|waits?)\b").is_match(clause)
}

/// "If it still says 18%, tell me and I'll check" reports back on a check he may run.
fn conditional_report(sentence: &str) -> bool {
    lookaround!(r"(?i)^if (?!you\b).*\bI'll\b").is_match(sentence).unwrap_or(false)
}

/// The match of a phrase that asks him, `None` when the sentence only describes or negates it.
fn live<'a>((re, kind): &Phrase, sentence: &'a str) -> Option<Match<'a>> {
    let found = match kind {
        Kind::Addressed => re.captures(sentence)?.get(1)?,
        _ => re.find(sentence)?,
    };
    if *kind == Kind::Need && (in_relative_clause(sentence, found.start()) || past_act_without_him(sentence, found.start())) {
        return None;
    }
    if *kind == Kind::TellMe && conditional_report(sentence) {
        return None;
    }
    let asks = !exempt::negated_before(sentence, found.start())
        && !exempt::pipe_listed(sentence, &found)
        && !exempt::panel_named(sentence, &found);
    asks.then_some(found)
}

/// The phrase a sentence asks with, and whether it says work waits on him.
pub(super) fn asking_phrase(sentence: &str) -> Option<(String, bool)> {
    if let Some(found) = HARD.iter().find_map(|p| live(p, sentence)) {
        return Some((found.as_str().to_string(), true));
    }
    SOFT.iter().find_map(|p| live(p, sentence)).map(|found| (found.as_str().to_string(), false))
}
