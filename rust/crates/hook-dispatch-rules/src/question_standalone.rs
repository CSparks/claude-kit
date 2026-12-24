//! Each question of a questionnaire makes sense with nothing else on screen (hooks/lib/question-standalone.mjs).

use kit_base::jstext;
use kit_store::dispatch::question_checks::{STANDALONE_OPTION_MIN_WORDS, STANDALONE_QUESTION_MIN_WORDS};
use serde_json::Value;

use crate::js::{collapse, first, head16, re, text};

/// The rule as one line, for the block message and `q gates question`.
pub fn standalone_rule() -> String {
    format!("the dialog makes sense alone (KIT-D182): each question line names what is being decided in plain words (at least {STANDALONE_QUESTION_MIN_WORDS} words), and each option description says what that option does on a concrete example (at least {STANDALONE_OPTION_MIN_WORDS} words with a number, a quoted name, a named thing such as Song mode, or \"for example\" / \"such as\"); neither points at the summary (\"see above\", \"the summary\", \"Option A\")")
}

#[derive(Clone, Debug, PartialEq)]
pub struct StandaloneProblem {
    pub header: String,
    /// "question" or `option "<label>"`.
    pub place: String,
    pub why: String,
}

fn plain(raw: &str) -> String {
    let untagged = re!(r"(?i)\[[a-z-]+:[^\]]*\]").replace_all(raw, " ").into_owned();
    jstext::trim(&collapse(&untagged)).to_string()
}

fn words_of(raw: &str) -> Vec<String> {
    plain(raw).split(' ').filter(|w| !w.is_empty()).map(str::to_string).collect()
}

fn names_something(words: &[String]) -> bool {
    words.iter().enumerate().any(|(i, word)| {
        if i == 0 || re!("[.!?]$").is_match(&words[i - 1]) {
            return false;
        }
        let bare = re!(r#"^[("'“]+|[)"'”.,;:!?]+$"#).replace_all(word, "");
        re!("^[A-Z]").is_match(&bare) && !["I", "Chris", "Claude"].contains(&bare.as_ref()) && !re!("^[A-Z]$").is_match(&bare)
    })
}

fn has_example(description: &str) -> bool {
    re!(r"(?i)\bfor example\b|\bfor instance\b|\be\.g\.|\bsuch as\b|\blike\b|\bincluding\b").is_match(description)
        || re!(r"\d").is_match(description)
        || re!(r#""[^"]{2,}"|“[^”]{2,}”|`[^`]{2,}`|(?:^|[\s(])'[^']{2,}'(?:$|[\s.,;:!?)])"#).is_match(description)
        || names_something(&words_of(description))
}

fn points_at_summary(plain_text: &str) -> bool {
    re!(r"\b(?:see|as|described|explained|listed|shown|outlined|mentioned)\s+(?:above|below|earlier)\b|\b(?:the|this|my) summary\b").is_match(plain_text)
}

fn counted(count: usize) -> String {
    format!("{count} word{}", if count == 1 { "" } else { "s" })
}

fn question_why(raw: &str) -> String {
    let count = words_of(raw).len();
    if count < STANDALONE_QUESTION_MIN_WORDS {
        return format!("the question line has {}; name what is being decided in plain words", counted(count));
    }
    if points_at_summary(&plain(raw)) {
        return "the question line points at the summary; say what is being decided in the line itself".to_string();
    }
    String::new()
}

fn option_why(description: &str) -> String {
    let shown = plain(description);
    let count = words_of(&shown).len();
    if count < STANDALONE_OPTION_MIN_WORDS {
        return format!("the description has {}; say what this option does", counted(count));
    }
    if points_at_summary(&shown) || re!(r"\b[Oo]ption [A-D]\b").is_match(&shown) {
        return "the description points at the summary; say what this option does in the description itself".to_string();
    }
    if !has_example(&shown) {
        return "the description gives no concrete example of the effect (a number, a quoted name, a named thing, or \"for example\" / \"such as\")".to_string();
    }
    String::new()
}

/// One entry per question line or option that does not stand alone.
pub fn standalone_problems(questions: &Value) -> Vec<StandaloneProblem> {
    let mut problems = Vec::new();
    for q in questions.as_array().into_iter().flatten() {
        let header = match text(q, "header") {
            "" => head16(&plain(text(q, "question")), 40),
            given => given.to_string(),
        };
        let asked = question_why(text(q, "question"));
        if !asked.is_empty() {
            problems.push(StandaloneProblem { header: header.clone(), place: "question".to_string(), why: asked });
        }
        for option in q.get("options").and_then(Value::as_array).into_iter().flatten() {
            let why = option_why(text(option, "description"));
            if !why.is_empty() {
                problems.push(StandaloneProblem { header: header.clone(), place: format!("option \"{}\"", first(option, &["label"])), why });
            }
        }
    }
    problems
}
