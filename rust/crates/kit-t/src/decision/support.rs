//! A decision that quotes the maintainer states as ruled only what the quote holds (scripts/decision-support.mjs). A part of
//! the title that shares no subject word with his words refuses the record; such a sentence of the summary or the decision
//! is kept and marked. A sentence left unmarked is not thereby his: one word of his in it is enough.

use kit_base::jstext::{is_space, trim};

use super::quotes::{maintainer_quotes, paragraph_at};
use super::words::{subject, Words};
use crate::pattern::pattern;

const NOT_HIS: &str = "[not his words]";
/// A sentence of fewer subject words is not judged.
const JUDGED_WORDS: usize = 3;
const SHORTEST_STEM: usize = 3;
const DASH: char = '—';

/// A text with its marks, and the parts that got one.
#[derive(Debug, Default, PartialEq)]
pub struct Marked {
    pub text: String,
    pub parts: Vec<String>,
}

fn stem(word: &str) -> String {
    let cut = pattern!(r"(?:ing|ed|es|ly|s|e)$").replace(word, "");
    if cut.len() >= SHORTEST_STEM { cut.into_owned() } else { word.to_string() }
}

fn stems(text: &str) -> Words {
    let text = pattern!(r"\b[A-Z]+-[A-Z]\d+\b").replace_all(text, " ");
    subject(&text, &Words::new()).iter().map(|word| stem(word)).collect()
}

fn is_named_as_not_his(text: &str) -> bool {
    pattern!(r"(?i)not his words|\bassistant\b|claude's (?:reading|wording|inference)").is_match(text)
}

/// Judges the sentences of a record by the words its body quotes; nothing is judged where it quotes none.
struct Judge(Option<Words>);

impl Judge {
    fn of(body: &str) -> Judge {
        Judge(Some(maintainer_quotes(body)).filter(|quotes| !quotes.is_empty()).map(|quotes| stems(&quotes)))
    }

    fn is_unheld(&self, sentence: &str) -> bool {
        let Some(his) = &self.0 else { return false };
        let own = stems(sentence);
        own.len() >= JUDGED_WORDS && !is_named_as_not_his(sentence) && own.is_disjoint(his)
    }
}

fn starts_with_dash(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(is_space) && chars.next() == Some(DASH) && chars.next().is_some_and(is_space)
}

fn ends_a_word(rest: &str) -> bool {
    rest.chars().next().is_none_or(is_space)
}

/// Whether only space is left up to the end of the line or the text.
fn ends_the_line(rest: &str) -> bool {
    let after = rest.trim_start_matches(is_space);
    after.is_empty() || rest[..rest.len() - after.len()].contains('\n')
}

/// Where the sentence that starts with `text` ends: after a mark with space behind it, before a dash between spaces, or at
/// the end of its line.
fn sentence_end(text: &str) -> usize {
    for (at, c) in text.char_indices().skip(1) {
        let rest = &text[at..];
        let next = at + c.len_utf8();
        if ".;:!?".contains(c) && ends_a_word(&text[next..]) {
            return next;
        }
        if starts_with_dash(rest) || ends_the_line(rest) {
            return at;
        }
    }
    text.len()
}

/// The sentences of a text by where they stand.
fn sentences(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(skipped) = text[at..].find(|c| !is_space(c)) {
        let start = at + skipped;
        at = start + sentence_end(&text[start..]);
        out.push((start, &text[start..at]));
    }
    out
}

/// The parts of a title: a comma ends one too.
fn title_parts(title: &str) -> Vec<&str> {
    let (mut out, mut start, mut skip_to) = (Vec::new(), 0, 0);
    for (at, c) in title.char_indices() {
        let mark = match c {
            _ if at < skip_to => 0,
            ',' | ';' | ':' | '.' if ends_a_word(&title[at + c.len_utf8()..]) => c.len_utf8(),
            _ if starts_with_dash(&title[at..]) => title[at..].chars().take(3).map(char::len_utf8).sum(),
            _ => 0,
        };
        if mark > 0 {
            out.push(&title[start..at]);
            start = at + mark;
            skip_to = start;
        }
    }
    out.push(&title[start..]);
    out.into_iter().map(trim).collect()
}

fn unmarked(title: &str) -> String {
    pattern!(r"\s*\[not his words: [^\]]*\]\s*$").replace(title, "").into_owned()
}

/// Why a title is refused: it states as ruled what his words do not hold.
pub fn title_problem(title: &str, body: &str) -> Option<String> {
    let (title, judge) = (unmarked(title), Judge::of(body));
    let parts: Vec<String> = sentences(&title).into_iter().filter(|(_, part)| judge.is_unheld(part)).map(|(_, part)| format!("\"{part}\"")).collect();
    (!parts.is_empty()).then(|| {
        [
            format!("the title states as ruled what his quoted words do not hold: {}.", parts.join(", ")),
            format!("  his words: \"{}\"", maintainer_quotes(body)),
            "  Readers take the title for the ruling. Title it in his words, and put what you concluded in an **Assistant-added:** paragraph.".to_string(),
            "  If he approved something you put to him, quote that in the **Maintainer:** paragraph with his answer: asked \"<what you put to him>\", he said \"<his answer>\".".to_string(),
        ]
        .join("\n")
    })
}

/// The title with one mark after it for all parts his words do not hold, a part of one subject word included. A mark it
/// carries already is judged again: the quotes may have grown.
pub fn marked_title(title: &str, body: &str) -> Marked {
    let title = unmarked(title);
    let Some(his) = Judge::of(body).0.filter(|_| !is_named_as_not_his(&title)) else { return Marked { text: title, parts: Vec::new() } };
    let is_unheld = |part: &&str| {
        let own = stems(part);
        !own.is_empty() && own.is_disjoint(&his)
    };
    let parts: Vec<String> = title_parts(&title).into_iter().filter(is_unheld).map(str::to_string).collect();
    let text = if parts.is_empty() { title } else { format!("{title} [not his words: {}]", parts.join("; ")) };
    Marked { text, parts }
}

/// The text with a mark after each sentence his words do not hold.
pub fn marked(text: &str, body: &str) -> Marked {
    let judge = Judge::of(body);
    let (mut out, mut from) = (Marked::default(), 0);
    for (at, sentence) in sentences(text) {
        let end = at + sentence.len();
        if judge.is_unheld(sentence) && !text[end..].trim_start_matches(is_space).starts_with(NOT_HIS) {
            out.text.push_str(&format!("{} {NOT_HIS}", &text[from..end]));
            out.parts.push(sentence.to_string());
            from = end;
        }
    }
    out.text.push_str(&text[from..]);
    out
}

/// [`marked`] for the **Decision:** paragraph of a body.
pub fn marked_decision(body: &str) -> Marked {
    let Some(label) = body.find(DECISION) else { return Marked { text: body.to_string(), parts: Vec::new() } };
    let from = label + DECISION.len();
    let paragraph = paragraph_at(body, from);
    let Marked { text, parts } = marked(paragraph, body);
    Marked { text: format!("{}{text}{}", &body[..from], &body[from + paragraph.len()..]), parts }
}

pub const DECISION: &str = "**Decision:**";

/// What the writer is told of the marks, without the last line end; `None` when there are none.
pub fn told(verb: &str, marks: &[&Marked]) -> Option<String> {
    let parts: String = marks.iter().flat_map(|marked| &marked.parts).map(|part| format!("  \"{part}\"\n")).collect();
    (!parts.is_empty()).then(|| {
        format!("{verb}: marked {NOT_HIS}, for no subject word of theirs is in his quoted words:\n{parts}  Say it in his words, or move it to an **Assistant-added:** paragraph.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = "**Maintainer:** \"No... it should not be individual programs. I was referring to the code.\"\n\n**Decision:** Modularity is in the source code. A patch graph run at play time is not how shipped machines work.\n\n**Why:** the first patch-run voice cost about nine times the hand-written one.";

    #[test]
    fn a_title_his_words_do_not_hold_is_refused_and_a_short_part_is_marked() {
        let refused = title_problem("Modular means the code; a shipped machine compiles to one loop", BODY).unwrap();
        assert!(refused.contains("do not hold: \"a shipped machine compiles to one loop\".\n  his words: \"No... it should not"), "{refused}");
        assert_eq!(title_problem("Modular refers to the code, not individual programs", BODY), None);
        assert_eq!(title_problem("A shipped machine compiles to one loop", "**Decision:** x"), None);
        let marked = marked_title("The code, one loop", BODY);
        assert_eq!(marked.text, "The code, one loop [not his words: one loop]");
        assert_eq!(marked_title(&marked.text, "**Maintainer:** \"the code is a loop\"").text, "The code, one loop");
    }

    #[test]
    fn a_sentence_his_words_do_not_hold_is_marked_once() {
        let decision = marked_decision(BODY);
        assert!(decision.text.contains("the source code. A patch graph run at play time is not how shipped machines work. [not his words]\n\n**Why:**"), "{}", decision.text);
        assert_eq!(decision.parts, ["A patch graph run at play time is not how shipped machines work."]);
        let again = marked_decision(&decision.text);
        assert!(again.parts.is_empty() && again.text == decision.text);
        assert!(marked("The assistant reads this as one compiled loop per machine.", BODY).parts.is_empty());
        assert!(told("t x", &[&decision]).is_some_and(|said| said.starts_with("t x: marked [not his words], for") && said.contains("\n  \"A patch graph")));
        assert_eq!(told("t x", &[&again]), None);
    }

    #[test]
    fn sentences_and_title_parts_end_where_a_reader_ends_them() {
        let texts = |text| sentences(text).into_iter().map(|(_, sentence)| sentence).collect::<Vec<_>>();
        assert_eq!(texts(" a.b c. d — e  \n- f: g\n\nh  "), ["a.b c.", "d", "— e", "- f:", "g", "h"]);
        assert_eq!(texts("."), ["."]);
        assert_eq!(title_parts("a, b — c: d.e"), ["a", "b", "c", "d.e"]);
    }
}
