//! Each bold label of a decision's body starts a paragraph of its own (scripts/md-labels.mjs), so a page shows blocks.

use kit_base::jstext::trim;

use crate::pattern::pattern;

/// The body with an empty line before every label that follows other text, outside code fences.
pub fn label_paragraphs(body: &str) -> String {
    let body = pattern!(r#"([.!?)"”'])[ \t]+(\*\*[A-Z][\w' -]{0,40}:\*\*)"#).replace_all(body, "$1\n\n$2");
    let mut out: Vec<&str> = Vec::new();
    let mut is_fenced = false;
    for line in body.split('\n') {
        is_fenced ^= pattern!(r"^\s*```").is_match(line);
        let is_label = !is_fenced && pattern!(r"^\*\*[A-Z][\w' -]{0,40}:\*\*").is_match(line);
        if is_label && out.last().is_some_and(|before| !trim(before).is_empty()) {
            out.push("");
        }
        out.push(line);
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_after_other_text_starts_a_paragraph() {
        assert_eq!(label_paragraphs("**Decision:** a. **Why:** b\n**Later:** c"), "**Decision:** a.\n\n**Why:** b\n\n**Later:** c");
        assert_eq!(label_paragraphs("a **Why:** b\n```\nx\n**Why:** c\n```"), "a **Why:** b\n```\nx\n**Why:** c\n```");
    }
}
