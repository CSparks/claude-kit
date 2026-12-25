//! For each phrase the prose-ask gate matched, a wording that passes when the sentence only describes
//! (hooks/lib/prose-ask-rewording.mjs).

use crate::js::pattern;
use crate::prose_ask::prose_ask_matches;

pub const CONCRETE_LEAD: &str = "This sentence with the phrase swapped for a verb that names who acts (use it only when nothing waits on him):";
const SWAP_VERB: &str = "report";

pub struct Rewording {
    pub kind: &'static str,
    pub example: &'static str,
}

/// The wording for the phrase: the first kind whose pattern matches it, else the request.
pub fn rewording_for(phrase: &str) -> Rewording {
    let of = |kind, example| Rewording { kind, example };
    if pattern!(r"(?i)\bcalls?\b|\bup to\b|\byours to\b|\bfor (?:you|chris) to\b|\bopen for\b|\bwhich\b|\bwaiting\b|\bawaiting\b").is_match(phrase) {
        of("a choice left with the maintainer", "The choice goes into a questionnaire this turn; the rest of the work runs on.")
    } else if pattern!(r"(?i)\bneeds?\b|\bpending\b|\bfrom (?:you|chris)\b|\bapproval\b|\bgo-ahead\b|\bsign-?off\b").is_match(phrase) {
        of("a decision or input a report will carry", "The planner lists any open questions in its report; each one goes into a questionnaire when it comes back.")
    } else if pattern!(r"(?i)\bwant me to\b|\bdo you want\b|\bshould I\b|\bshall I\b|\bwould you like me to\b|\bif you\b|\bI (?:can|could|will|would|'ll)\b").is_match(phrase) {
        of("an offer or a question about the next step", "Claude runs the next step now and reports the result.")
    } else if pattern!(r"(?i)\blet me know\b|\btell me\b|\bsay the word\b|\bsay so\b|\bjust\b|\bsimply\b|\bonce you\b").is_match(phrase) {
        of("a hand-back asking to be told", "The reviewer flags anything that looks wrong in its report.")
    } else {
        of("a request", "Claude does the next step and reports it; anything only the maintainer can decide goes into a questionnaire.")
    }
}

/// The sentence with its hand-back phrase swapped, or `None` when the phrase has no swap or the result still matches.
pub fn rewrite_sentence(sentence: &str, phrase: &str) -> Option<String> {
    if !pattern!(r"(?i)^(?:tell me|let me know)$").is_match(phrase) {
        return None;
    }
    let at = sentence.to_ascii_lowercase().find(&phrase.to_ascii_lowercase())?;
    let verb = if phrase.starts_with(|c: char| c.is_ascii_uppercase()) { "Report" } else { SWAP_VERB };
    let reworded = format!("{}{verb}{}", &sentence[..at], &sentence[at + phrase.len()..]);
    prose_ask_matches(&reworded).is_empty().then_some(reworded)
}
