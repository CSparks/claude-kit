//! The words of a questionnaire as the question gates read them, and the sentence splitter they share.

use serde_json::Value;

fn text_of<'a>(of: &'a Value, key: &str) -> &'a str {
    of.get(key).and_then(Value::as_str).unwrap_or("")
}

pub fn header(question: &Value) -> &str {
    text_of(question, "header")
}

pub fn question(of: &Value) -> &str {
    text_of(of, "question")
}

pub fn label(option: &Value) -> &str {
    text_of(option, "label")
}

pub fn description(option: &Value) -> &str {
    text_of(option, "description")
}

pub fn options(question: &Value) -> &[Value] {
    question.get("options").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

/// The questions of a tool input's `questions`; none when it is no list.
pub fn list(questions: &Value) -> &[Value] {
    questions.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn joined(parts: Vec<&str>) -> String {
    parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Header and question: what is asked, the options left out.
pub fn asked(q: &Value) -> String {
    joined(vec![header(q), question(q)])
}

/// Header, question, then each option's label and description.
pub fn whole(q: &Value) -> String {
    let mut parts = vec![header(q), question(q)];
    parts.extend(options(q).iter().flat_map(|o| [label(o), description(o)]));
    joined(parts)
}

/// What splits `text` into sentences: whitespace after `.`, `!` or `?` (with `before_capital`, only before a capital or
/// `(`), a line end, and with `semicolons` a `;`.
pub fn sentences(text: &str, before_capital: bool, semicolons: bool) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut resume = 0;
    let mut previous = ' ';
    for (at, ch) in text.char_indices() {
        let before = std::mem::replace(&mut previous, ch);
        if at < resume {
            continue;
        }
        let next_word = |skipped: &dyn Fn(char) -> bool| text[at..].find(|c: char| !skipped(c)).map_or(text.len(), |n| at + n);
        let cut = if semicolons && ch == ';' {
            Some(at + 1)
        } else if ch.is_whitespace() {
            let after = next_word(&char::is_whitespace);
            let next = text[after..].chars().next();
            let ends = matches!(before, '.' | '!' | '?') && (!before_capital || next.is_some_and(|c| c.is_ascii_uppercase() || c == '('));
            if ends {
                Some(after)
            } else {
                (ch == '\n').then(|| next_word(&|c| c == '\n'))
            }
        } else {
            None
        };
        if let Some(to) = cut {
            out.push(&text[start..at]);
            start = to;
            resume = to;
        }
    }
    out.push(&text[start..]);
    out
}
