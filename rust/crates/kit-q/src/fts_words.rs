//! The words of a `q fts` call: its options and the full-text expression its other words make (scripts/q-model.mjs).

use std::sync::LazyLock;

use kit_store::js::number;
use regex::Regex;

use crate::Stop;

/// The most items shown when `--limit` names no other number.
const LIMIT: usize = 25;
/// What joins two words of an expression, written in capitals.
const OPERATORS: [&str; 3] = ["AND", "OR", "NOT"];
/// An expression that matches nothing.
const NOTHING: &str = "\"\"";

fn compiled(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a pattern of this crate compiles")
}

/// A phrase in quotes, or one word.
static WORD: LazyLock<Regex> = LazyLock::new(|| compiled(r#""[^"]*"\*?|\S+"#));
static INDEXABLE: LazyLock<Regex> = LazyLock::new(|| compiled(r"[\p{L}\p{N}]"));

fn words(text: &str) -> Vec<&str> {
    WORD.find_iter(text).map(|word| word.as_str()).collect()
}

fn is_operator(word: &str) -> bool {
    OPERATORS.contains(&word)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Asked {
    pub scope: Option<String>,
    pub project: Option<String>,
    /// `None` shows every item.
    pub limit: Option<usize>,
    /// An item with any of the words will do.
    pub any: bool,
    /// The words that are no option.
    pub query: String,
}

fn limit(value: &str) -> Result<Option<usize>, Stop> {
    let count = number(value);
    if count.is_nan() || count.fract() != 0.0 || count < 0.0 {
        return Err(Stop::message("fts --limit takes a whole number (0 = all)."));
    }
    Ok((count != 0.0).then_some(count as usize))
}

/// The options may stand anywhere; one that lacks its value is a word like any other.
pub fn read(text: &str) -> Result<Asked, Stop> {
    let mut asked = Asked { scope: None, project: None, limit: Some(LIMIT), any: false, query: String::new() };
    let mut left: Vec<&str> = Vec::new();
    let all = words(text);
    let mut at = 0;
    while let Some(word) = all.get(at) {
        let value = all.get(at + 1);
        at += 1;
        match (*word, value) {
            ("--any", _) => {
                asked.any = true;
                continue;
            }
            ("--scope", Some(value)) => asked.scope = Some((*value).to_string()),
            ("--project", Some(value)) => asked.project = Some((*value).to_string()),
            ("--limit", Some(value)) => asked.limit = limit(value)?,
            _ => {
                left.push(word);
                continue;
            }
        }
        at += 1;
    }
    if asked.project.is_some() && asked.scope.is_some() {
        return Err(Stop::message("fts takes --scope or --project, not both."));
    }
    asked.query = left.join(" ");
    Ok(asked)
}

/// Each word quoted, so its punctuation is text and no syntax: `ask-first` is the phrase "ask first". A `*` at the end,
/// an operator between two words and a phrase already in quotes keep their meaning.
pub fn all_words(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for word in words(text) {
        if is_operator(word) {
            if out.last().is_some_and(|last| !is_operator(last)) {
                out.push(word.to_string());
            }
        } else if word.starts_with('"') {
            out.push(word.to_string());
        } else {
            let (stem, star) = word.strip_suffix('*').map_or((word, ""), |stem| (stem, "*"));
            if INDEXABLE.is_match(stem) {
                out.push(format!("\"{}\"{star}", stem.replace('"', "\"\"")));
            }
        }
    }
    while out.last().is_some_and(|last| is_operator(last)) {
        out.pop();
    }
    if out.is_empty() { NOTHING.to_string() } else { out.join(" ") }
}

/// The same words, any one of them enough.
pub fn any_word(text: &str) -> String {
    let strict = all_words(text);
    let terms: Vec<&str> = words(&strict).into_iter().filter(|word| !is_operator(word)).collect();
    if terms.len() > 1 { terms.join(" OR ") } else { strict }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn punctuation_is_text_and_the_operators_stay() {
        assert_eq!(all_words("no ask-first gate"), r#""no" "ask-first" "gate""#);
        assert_eq!(all_words(r#"widget* AND "two words" OR"#), r#""widget"* AND "two words""#);
        assert_eq!(all_words("AND -- a"), r#""a""#);
        assert_eq!((all_words(""), all_words("- *")), (NOTHING.to_string(), NOTHING.to_string()));
    }

    #[test]
    fn any_word_joins_the_words_by_or() {
        assert_eq!(any_word("a AND b-c d*"), r#""a" OR "b-c" OR "d"*"#);
        assert_eq!(any_word("alone"), r#""alone""#);
    }

    #[test]
    fn the_options_are_taken_from_anywhere() {
        let asked = read("road --limit 3 width --scope RDG --any").unwrap();
        assert_eq!((asked.query.as_str(), asked.limit, asked.scope.as_deref(), asked.any), ("road width", Some(3), Some("RDG"), true));
        assert_eq!(read("a --limit 0").unwrap().limit, None);
        assert_eq!(read("a --limit").unwrap().query, "a --limit");
        assert!(matches!(read("a --limit two"), Err(Stop::Message(text)) if text.contains("whole number")));
        assert!(matches!(read("a --scope A --project b"), Err(Stop::Message(text)) if text.contains("not both")));
    }
}
