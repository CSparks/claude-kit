//! The questions in a message the maintainer wrote (hooks/lib/asked-detect.mjs): a sentence ending in "?", a "why/how
//! ..." sentence with a verb and no "?", or a statement of not knowing. A polite request is no question.

use crate::js::{first_units, pattern, sentences, squash, units_len};
use crate::prose_ask::{blocks_removed, own_voice};

pub const MAX_QUESTIONS: usize = 6;
const MIN_CHARS: usize = 3;
const MAX_CHARS: usize = 600;

fn is_question(sentence: &str) -> bool {
    let text = squash(&own_voice(sentence));
    if units_len(&text) < MIN_CHARS {
        return false;
    }
    if text.ends_with('?') {
        let opener = pattern!(r"(?i)^(?:can|could|would|will)\s+you\b");
        let asks_to_know = pattern!(r"(?i)\b(?:tell|explain|say|confirm|why|how|what|which|whether|if|where|when|who)\b");
        return !(opener.is_match(&text) && !asks_to_know.is_match(&opener.replace(&text, "")));
    }
    let not_knowing = pattern!(
        r"(?i)\b(?:i\s+(?:don'?t|do not|didn'?t|can'?t|cannot|couldn'?t)\s+(?:know|understand|get|see|remember)|i(?:'m| am)\s+(?:not sure|unsure|confused|wondering)|i\s+wonder|(?:have\s+)?no idea|not sure|unclear)\b[^.?!\n]{0,60}?\b(?:why|how|what|where|when|who|which|if|whether)\b"
    );
    let imperative_ask = pattern!(r"(?i)^(?:tell me|explain|show me)\b[^.?!\n]*\b(?:why|how|what|which|whether|if)\b");
    if not_knowing.is_match(&text) || imperative_ask.is_match(&text) {
        return true;
    }
    let wh_start = pattern!(r"(?i)^(?:why|how|what|when|where|who|whom|whose|which)\b");
    let wh_verb = pattern!(
        r"(?i)^(?:why|how|what|when|where|who|whom|whose|which)\s+(?:\w+\s+){0,3}?(?:is|are|was|were|do|does|did|can|could|should|would|will|has|have|had|isn't|aren't|wasn't|doesn't|didn't|won't|can't|couldn't|shouldn't|wouldn't|hasn't|haven't)\b"
    );
    let wh_statement = pattern!(r"(?i)^(?:what|how|why)\s+(?:i|we)\s+(?:mean|meant|changed|did|do|want|need|think|found|said)\b");
    wh_start.is_match(&text) && wh_verb.is_match(&text) && !wh_statement.is_match(&text) && !text.ends_with('!')
}

/// Each question sentence as written, oldest first, at most `MAX_QUESTIONS`.
pub fn questions_in(text: &str) -> Vec<String> {
    let body = blocks_removed(text);
    sentences(&body)
        .into_iter()
        .map(squash)
        .filter(|s| !s.is_empty() && is_question(s))
        .take(MAX_QUESTIONS)
        .map(|s| first_units(&s, MAX_CHARS))
        .collect()
}
