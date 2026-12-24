//! The standard for the summary above a questionnaire (hooks/lib/question-brief.mjs): its presence, length and stored
//! form are judged; its wording is free.

use super::js;

pub const BRIEF_MIN_WORDS: usize = 40;

/// The rule as one line.
pub fn brief_rule() -> String {
    format!("a plain summary first, as reply text in the same message as the call and directly above it (what is being decided, what each option does and costs, your recommendation), at least {BRIEF_MIN_WORDS} words, then the questionnaire, whose questions never carry the summary; a re-ask needs its own")
}

pub fn word_count(text: &str) -> usize {
    js::words_of(text).count()
}

#[derive(Debug, PartialEq, Eq)]
pub struct BriefProblem {
    pub part: &'static str,
    pub wanted: String,
}

/// Empty when the summary passes. A narration copy above the call fails at any length.
pub fn brief_problems(prose: &str, narration_only: bool) -> Vec<BriefProblem> {
    let words = word_count(prose);
    let problem = |wanted: String| vec![BriefProblem { part: "summary", wanted }];
    if narration_only {
        return problem(format!("{}; only a short narration copy stands above the call ({words} words as stored), and that copy is all the maintainer saw", brief_rule()));
    }
    if words >= BRIEF_MIN_WORDS {
        Vec::new()
    } else {
        problem(format!("{}; the text counted before the call has {words} words", brief_rule()))
    }
}
