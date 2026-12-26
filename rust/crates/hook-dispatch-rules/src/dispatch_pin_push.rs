//! The warning on a brief that orders a game push while it holds the framework pin (KIT-T2416). Game code that needs a
//! newer framework commit cannot be pushed until the pin moves, so the writer can meet only one of the two orders.

use crate::js::re;

pub const PIN_PUSH_NOTE: &str = "WARNING (KIT-T2416): this brief orders a push and holds the game pin. Game code that needs a newer framework commit is refused at the push, so the writer cannot do both. Say which wins: \"commit by name; push only if it needs no pin change\", or release the pin.";

pub fn pin_push_note(prompt: &str) -> Option<&'static str> {
    let holds = re!(r"(?i)\bhold(?:ing)?\b[^.;\n]{0,60}\bpin\b");
    let pushes = re!(r"(?i)(?:\b(?:and|then)\s+|^\s*(?:[-*]\s*)?)push\b|\bpush\s+(?:it|them|your|the game|game)\b");
    let negated = re!(r"(?i)\b(?:not|never|don'?t|no)\s+(?:\w+\s+){0,3}?push\b");
    let framework = re!(r"(?i)\b(?:framework|rapid-game)\b");
    let pin = re!(r"(?i)\bpin\b");
    let condition = re!(r"(?i)\b(?:if|unless|only|until|after|once)\b");
    if !holds.is_match(prompt) {
        return None;
    }
    let clauses: Vec<&str> = prompt.split(['.', ';', '\n']).filter(|clause| clause.to_lowercase().contains("push")).collect();
    if clauses.iter().any(|clause| pin.is_match(clause) && condition.is_match(clause) && !holds.is_match(clause)) {
        return None;
    }
    let ordered = clauses.iter().any(|clause| pushes.is_match(clause) && !negated.is_match(clause) && !framework.is_match(clause));
    ordered.then_some(PIN_PUSH_NOTE)
}

#[cfg(test)]
mod tests {
    use super::pin_push_note;

    #[test]
    fn a_push_ordered_beside_a_held_pin_is_flagged() {
        for brief in [
            "Commit and push; hold the game pin.",
            "Fix the far cars.\n- Push your game files when the check passes\nHold the pin until told the others are done.",
            "Commit, and push it. While the framework writers run, hold the game pin.",
        ] {
            assert!(pin_push_note(brief).is_some(), "{brief}");
        }
    }

    #[test]
    fn a_brief_that_says_which_wins_is_not_flagged() {
        for brief in [
            "Commit and push.",
            "Hold the game pin.",
            "Commit and push framework work; hold the game pin until told the others are done.",
            "Commit your game files by name, do not push; hold the game pin.",
            "Hold the game pin. Commit by name and push if it needs no pin change.",
            "Commit by name; do not push if the push would need the pin. Hold the pin.",
        ] {
            assert_eq!(pin_push_note(brief), None, "{brief}");
        }
    }
}
