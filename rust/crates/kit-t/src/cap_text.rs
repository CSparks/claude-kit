//! A title and a file name from free words (scripts/triage/cap-text.mjs).

use kit_base::jstext::{is_space, trim};
use kit_store::questions::js::{collapse_space, utf16_len, utf16_prefix};

use crate::pattern::pattern;

const TITLE_UNITS: usize = 140;
const SLUG_LETTERS: usize = 48;
/// A cut at a sentence end has to keep this share of the line.
const SENTENCE_SHARE: f64 = 0.4;

/// `head` up to its last full stop, question or exclamation mark before a space, "" when that keeps too little.
fn whole_sentences(head: &str) -> &str {
    let ends = head.char_indices().zip(head.chars().skip(1)).filter(|((_, mark), next)| ".!?".contains(*mark) && is_space(*next));
    let kept = ends.last().map_or("", |((at, _), _)| &head[..=at]);
    if utf16_len(kept) as f64 >= utf16_len(head) as f64 * SENTENCE_SHARE { kept } else { "" }
}

/// The one-line label of a text: its first line, without a heading mark or options that were typed into it.
pub fn title(text: &str) -> String {
    let first = trim(text.split('\n').find(|line| !trim(line).is_empty()).unwrap_or_default());
    let line = pattern!(r"^#{1,6}[ \t]*").replace(first, "");
    let line = pattern!(r"(?i)\s+--(?:body|priority|type|project|title|note|done)\b[\s\S]*$").replace(&line, "");
    let line = pattern!(r"(?i)(?:\s+\b(?:type|priority|status|project)[ \t]*:[ \t]*\S+)+$").replace(&line, "");
    let line = collapse_space(&line);
    let line = trim(&line);
    if line.is_empty() {
        return "untitled capture".to_string();
    }
    if utf16_len(line) <= TITLE_UNITS {
        return line.to_string();
    }
    let head = utf16_prefix(line, TITLE_UNITS);
    let sentences = whole_sentences(&head);
    if !sentences.is_empty() {
        return sentences.to_string();
    }
    let cut = utf16_prefix(line, TITLE_UNITS - 1);
    let words = cut.rfind(' ').filter(|at| *at > 0).map_or(cut.as_str(), |at| &cut[..at]);
    format!("{}…", words.trim_end_matches(is_space))
}

/// The `(kind)` a capture starts with, "" without one, and the text after it.
pub fn kind_and_text(capture: &str) -> (&str, &str) {
    let text = trim(capture);
    match pattern!(r"(?i)^\(([a-z][\w-]*)\)").captures(text) {
        Some(found) => (found.get(1).map_or("", |kind| kind.as_str()), trim(&text[found[0].len()..])),
        None => ("", text),
    }
}

/// Lower-case words joined by dashes, `or` when no letter is left.
pub fn slug(text: &str, or: &str) -> String {
    slug_within(text, or, SLUG_LETTERS)
}

/// [`slug`] of at most `letters`.
pub fn slug_within(text: &str, or: &str, letters: usize) -> String {
    let text = text.to_lowercase();
    let dashed = pattern!(r"[^a-z\d]+").replace_all(&text, "-");
    let dashed = dashed.strip_prefix('-').unwrap_or(&dashed);
    let dashed = dashed.strip_suffix('-').unwrap_or(dashed);
    if dashed.is_empty() { or.to_string() } else { dashed.chars().take(letters).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_is_the_first_line_cut_at_a_sentence_or_a_word() {
        assert_eq!(title("\n## The  door sticks --priority high\nmore"), "The door sticks");
        assert_eq!(title("Door sticks type: bug"), "Door sticks");
        assert_eq!(title("  "), "untitled capture");
        let sentence = "a".repeat(70) + ". ";
        assert_eq!(title(&format!("{sentence}{}", "b ".repeat(60))), sentence.trim_end());
        let words = title(&"word ".repeat(40));
        assert!(words.ends_with("word…") && utf16_len(&words) <= TITLE_UNITS, "{words}");
    }

    #[test]
    fn a_slug_is_letters_and_dashes() {
        assert_eq!(slug("The door, open!", "item"), "the-door-open");
        assert_eq!(slug("…", "item"), "item");
    }
}
