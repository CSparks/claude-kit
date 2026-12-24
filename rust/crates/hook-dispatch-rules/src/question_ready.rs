//! Is the topic ready for a questionnaire (hooks/lib/question-ready.mjs): a floated idea is discussion, and a question
//! that restates the maintainer's own words is refused.

use kit_base::jstext;
use serde_json::Value;

use crate::js::{collapse, head16, re, tail16, text};
use crate::stems::stems;

const MIN_STATED_STEMS: usize = 4;
const QUOTE_CHARS: usize = 140;
const TAIL_CHARS: usize = 240;
const SHOUTING_SHARE: f64 = 0.6;
const MIN_SHOUTED_LETTERS: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub part: &'static str,
    pub wanted: String,
}

pub fn readiness_standard() -> [String; 2] {
    [
        "exploring: the newest maintainer message is not a question or a floated idea; answer those in prose and let the discussion converge, ask once the choice is his (a message that says \"ask me\" or invokes /decide invites the questionnaire; a message whose words after its last question sign off work (\"let's do X\", \"sounds good\") is ready; a turn whose prose says work waits on him (\"waiting on you\", \"your call\") also passes; prose in the same reply as the call is not on disk before the call, so an answer to his question goes above an earlier tool call, such as the --draft dry run, and the questionnaire follows in the same turn)".to_string(),
        format!("stated: no question restates what his newest message already says (every distinctive word of the question sentence, at least {MIN_STATED_STEMS}, is in his message; a question that names a detail he did not state asks something new); act on his words"),
    ]
}

fn exploring_words(text: &str) -> bool {
    re!(r"(?i)\?|\b(?:should we|should i|what if|maybe|perhaps|thoughts|wondering|could we|how about|what do you think|what about|trade-?offs?)\b").is_match(text)
}

fn invites(text: &str) -> bool {
    re!(r"(?i)\b(?:ask me|questionnaire|AskUserQuestion|\/decide|let'?s decide|pick (?:what|the|one)|what'?s next|which (?:one )?(?:do|should) (?:we|you)|your recommendation)\b").is_match(text)
}

fn rhetorical(tail: &str) -> bool {
    if re!(r"(?i)\b(?:what|which|how|why|who|where|when|should|could|would|can you|is it|are we|do we|do you)\b").is_match(tail) {
        return false;
    }
    let letters = tail.chars().filter(char::is_ascii_alphabetic).count();
    let upper = tail.chars().filter(char::is_ascii_uppercase).count();
    let shouted = letters >= MIN_SHOUTED_LETTERS && upper as f64 / letters as f64 >= SHOUTING_SHARE;
    re!(r"(?i)\b(?:fuck\w*|shit\w*|damn\w*|wtf|bullshit)\b").is_match(tail) || shouted
}

fn signed_after_question(tail: &str) -> bool {
    let Some(last) = tail.rfind('?') else { return false };
    let trailer = &tail[last + 1..];
    re!(r"(?i)\b(?:let['’]?s (?:do|go|ship|build|start|proceed|make)|go ahead|go with|just do it|ship it|sounds? (?:good|great|fine|right)|good plans?|approved|signed off|sign off on|agreed)\b").is_match(trailer)
        && !re!(r"(?i)\b(?:not|no|never|until|unless|wait|hold off)\b|n['’]t\b").is_match(trailer)
        && !exploring_words(trailer)
}

fn is_exploring(tail: &str) -> bool {
    let asked = if rhetorical(tail) { tail.replace('?', "") } else { tail.to_string() };
    exploring_words(&asked) && !signed_after_question(&asked)
}

fn ask_text(q: &Value) -> String {
    [text(q, "header"), text(q, "question")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
}

/// `answered`: an assistant prose reply already followed the message.
pub fn readiness_problems(last_user: &str, questions: &[Value], answered: bool) -> Vec<Problem> {
    let said = jstext::trim(last_user);
    if said.is_empty() {
        return Vec::new();
    }
    let quote = head16(&collapse(said), QUOTE_CHARS);
    let end = tail16(said, TAIL_CHARS);
    let tail = collapse(&end);
    let mut missing = Vec::new();
    if !answered && is_exploring(&end) && !invites(said) {
        missing.push(Problem { part: "exploring", wanted: format!("his newest message ends in a question or a floated idea (\"{tail}\") and no earlier prose reply has answered it (prose in the same reply as this call is not on disk before the call): answer it in prose and let the discussion reach a conclusion before asking") });
    }
    let said_stems = stems(said);
    let asking = stems("confirm proceed approve agree correct right please");
    for q in questions {
        let wanted: Vec<String> = stems(text(q, "question")).into_iter().filter(|w| !asking.contains(w)).collect();
        if wanted.len() >= MIN_STATED_STEMS && wanted.iter().all(|w| said_stems.contains(w)) {
            missing.push(Problem { part: "stated", wanted: format!("\"{}\" restates what he already said (\"{quote}\"): act on his words, do not ask them back", ask_text(q)) });
        }
    }
    missing
}
