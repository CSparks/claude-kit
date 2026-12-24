//! A questionnaire is refused unless its plain summary was kept by a dry run (hooks/lib/question-summary-kept.mjs).

use kit_base::Env;
use kit_store::questions::question_brief::{word_count, BRIEF_MIN_WORDS};
use kit_store::questions::summary_drafts::{draft_summary, summary_store_available};
use serde_json::Value;

pub fn kept_summary_fix() -> String {
    format!("add a \"summary\" field to the draft (at least {BRIEF_MIN_WORDS} words: what is decided, what each option does and costs, your recommendation) and dry-run it with q gates question --draft <file.json> until it prints PASS; send the call with exactly the same questions")
}

/// The refusal text, empty when a kept summary of the brief length exists or no folder can keep one.
pub fn kept_summary_problem(questions: &Value, now_ms: i64, env: &Env) -> String {
    let asked = questions.as_array().is_some_and(|q| !q.is_empty());
    if !asked || !summary_store_available(env) {
        return String::new();
    }
    let words = word_count(&draft_summary(questions, now_ms, env));
    if words >= BRIEF_MIN_WORDS {
        return String::new();
    }
    let have = if words == 0 {
        "no dry-run summary is kept for these questions".to_string()
    } else {
        format!("the kept summary for these questions has {words} words")
    };
    format!("{have}, and the plain summary must reach Chris with the call: prose written above a call can be stored as a short narration copy, so only a kept dry-run summary is certain to be shown above the dialog (KIT-T2034).\nFix: {}.", kept_summary_fix())
}
