//! For each phrase the prose-ask gate matched, a sentence that states what happens and asks nothing of him
//! (hooks/lib/prose-ask-rewording.mjs). The reply's own sentence is never reworded: a swapped verb keeps the ask.

use crate::js::regex;

pub struct Rewording {
    pub kind: &'static str,
    pub example: &'static str,
}

/// What a phrase that names a kind matches, and the wording for it. The request, last, takes every phrase left.
pub const REWORDINGS: [(&str, Rewording); 5] = [
    (
        r"\bcalls?\b|\bup to\b|\byours to\b|\bfor (?:you|chris) to\b|\bopen for\b|\bwhich\b|\bwaiting\b|\bawaiting\b",
        Rewording { kind: "a choice left with the maintainer", example: "The choice goes into a questionnaire this turn; the rest of the work runs on." },
    ),
    (
        r"\bneeds?\b|\bpending\b|\bfrom (?:you|chris)\b|\bapproval\b|\bgo-ahead\b|\bsign-?off\b",
        Rewording { kind: "a decision or input a report will carry", example: "The planner lists any open questions in its report; each one goes into a questionnaire when it comes back." },
    ),
    (
        r"\bwant me to\b|\bdo you want\b|\bshould I\b|\bshall I\b|\bwould you like me to\b|\bif you\b|\bI (?:can|could|will|would|'ll)\b",
        Rewording { kind: "an offer or a question about the next step", example: "Claude runs the next step now and reports the result." },
    ),
    (
        r"\blet me know\b|\btell me\b|\bsay the word\b|\bsay so\b|\bjust\b|\bsimply\b|\bonce you\b|\b(?:report|reply|respond|ping|message|write|check|come)\b",
        Rewording { kind: "a state of the work", example: "The deploy is still running." },
    ),
    (
        "",
        Rewording { kind: "a request", example: "Claude does the next step and reports it; anything only the maintainer can decide goes into a questionnaire." },
    ),
];

/// The wording for the phrase: the first kind whose pattern matches it.
pub fn rewording_for(phrase: &str) -> &'static Rewording {
    let [.., (_, request)] = &REWORDINGS;
    REWORDINGS.iter().find(|(source, _)| regex(&format!("(?i){source}")).is_match(phrase)).map_or(request, |(_, rewording)| rewording)
}
