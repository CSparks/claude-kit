//! What a decision's body quotes the maintainer with, and the refusals that rest on it (scripts/decision-attribution.mjs,
//! scripts/decision-rejected-answer.mjs).

use kit_base::jstext::{is_space, trim};
use kit_store::js::regex;
use kit_store::questions::answer_rejections::rejects;

use crate::pattern::pattern;

/// The text from `from` up to the next bold label that starts a line.
pub fn paragraph_at(body: &str, from: usize) -> &str {
    let rest = &body[from..];
    pattern!(r"\n\s*\*\*[A-Za-z][\w' -]*:\*\*").find(rest).map_or(rest, |next| &rest[..next.start()])
}

/// The quoted spans of a paragraph, then its `>` lines.
fn quoted(paragraph: &str) -> Vec<String> {
    let spans = pattern!(r#"["“]([^"”]+)["”]"#).captures_iter(paragraph);
    let lines = pattern!(r"(?m)^\s*>\s*([^\n\r\x{2028}\x{2029}]+)").captures_iter(paragraph);
    spans.chain(lines).map(|found| found[1].to_string()).collect()
}

/// All of his quoted words in the **Maintainer:** and **Later:** paragraphs, a question quoted there with his answer
/// included; "" when the body quotes none.
pub fn maintainer_quotes(body: &str) -> String {
    let labels = pattern!(r"\*\*(?:Maintainer|Later):\*\*").find_iter(body);
    labels.flat_map(|label| quoted(paragraph_at(body, label.end()))).collect::<Vec<_>>().join(" ")
}

/// The **Maintainer:** paragraph: up to a blank line before the next bold text.
fn maintainer_paragraph(body: &str) -> &str {
    let Some(label) = pattern!(r"\*\*Maintainer:\*\*").find(body) else { return "" };
    let rest = body[label.end()..].trim_end_matches(is_space);
    pattern!(r"\n\s*\n\*\*").find(rest).map_or(rest, |next| &rest[..next.start()])
}

/// Why a record whose `source` names the maintainer is refused: it does not hold his words.
pub fn attribution_problem(source: &str, body: &str, user: &str) -> Option<String> {
    if !regex(&format!(r"(?i)\b(?:maintainer|user|{})\b", regex::escape(user))).is_match(source) {
        return None;
    }
    let paragraph = maintainer_paragraph(body);
    let is_quoted = pattern!(r#"["“][^"”]{8,}["”]"#).is_match(paragraph) || pattern!(r"(?m)^\s*>\s*\S[^\n\r\x{2028}\x{2029}]{7,}").is_match(paragraph);
    (!is_quoted).then(|| {
        format!(
            "source '{}' names the maintainer, so the body needs a **Maintainer:** paragraph with their verbatim words (a > quote or \"double quotes\"); put anything you added in an **Assistant-added:** paragraph",
            trim(source)
        )
    })
}

/// Why a body that quotes an answer rejecting its question is refused: it says neither what he answered when asked again nor
/// what that question leaves open.
pub fn rejected_answer_problem(body: &str) -> Option<String> {
    let asked_again = pattern!(r#"(?i)\[re-asked:\s*["“]([^"”]*[^"”\s][^"”]*)["”][^\]]*\]"#);
    let paragraph = asked_again.replace(maintainer_paragraph(body), "");
    let rejected = quoted(&paragraph).into_iter().find(|answer| rejects(answer))?;
    if pattern!(r"(?i)\[not-ruled:\s*[^\]\s][^\]]*\]").is_match(body) || asked_again.captures(body).is_some_and(|again| !rejects(&again[1])) {
        return None;
    }
    Some(format!(
        "the quoted answer \"{}\" rejects its question or says it could not be followed, so it rules on nothing, any instruction beside it included (KIT-T2519). Ask again, with a plainer summary and options, then add [re-asked: \"<his answer, verbatim>\"] to the body; or record only what other answers settled and add [not-ruled: <what this question leaves open>]",
        trim(&rejected)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn his_words_are_the_spans_and_the_quote_lines_of_his_paragraphs() {
        let body = "**Maintainer:** \"one\" and “two”\r\n> three\r\n\r\n**Decision:** \"not his\"\n\n**Later:**\n> four";
        assert_eq!(maintainer_quotes(body), "one two three four");
        assert_eq!(maintainer_paragraph("x **Maintainer:** a\n**b** c\n\n**Why:** d"), " a\n**b** c");
        assert_eq!(maintainer_paragraph("**Maintainer:** a \n\n"), " a");
        assert_eq!((maintainer_quotes("**Decision:** \"x\""), maintainer_paragraph("none")), (String::new(), ""));
    }

    #[test]
    fn a_source_that_names_him_needs_his_words() {
        let is_refused = |source: &str, body: &str| attribution_problem(source, body, "ann").is_some();
        for source in ["maintainer 2026", "User said", "Ann (chat)"] {
            assert!(is_refused(source, "**Maintainer:** yes do it") && is_refused(source, "**Maintainer:** \"short\"") && is_refused(source, "> long enough words"), "{source}");
            assert!(!is_refused(source, "**Maintainer:** \"long enough words\"") && !is_refused(source, "**Maintainer:**\n> long enough words"), "{source}");
        }
        assert!(!is_refused("a study", "none") && !is_refused("annual report", "none"));
    }

    #[test]
    fn an_answer_that_rejects_its_question_rules_only_when_asked_again() {
        let body = |more: &str| format!("**Maintainer:** \"I don't understand the question\"{more}\n\n**Decision:** x");
        assert!(rejected_answer_problem(&body("")).is_some_and(|why| why.starts_with("the quoted answer \"I don't understand the question\" rejects")));
        assert!(rejected_answer_problem(&body(" [re-asked: \"I don't understand the question\"]")).is_some());
        assert_eq!(rejected_answer_problem(&body(" [re-asked: \"Paint it red.\"]")), None);
        assert_eq!(rejected_answer_problem(&body("\n[not-ruled: the colour]")), None);
        assert_eq!(rejected_answer_problem("**Maintainer:** \"Paint it red.\""), None);
    }
}
