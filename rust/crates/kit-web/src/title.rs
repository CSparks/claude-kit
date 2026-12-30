//! The title to show for a ticket whose stored one is only the cut-off beginning of its text: old titles were cut at 140
//! characters in the middle of a word. The file stays as it is.

use kit_base::jstext::{is_space, trim};
use kit_store::questions::js::utf16_len;

const CUT_FROM: usize = 100;
const MOST_SHOWN: usize = 300;

/// A pattern written the way JavaScript reads it, compiled once.
macro_rules! pattern {
    ($source:expr) => {{
        static PATTERN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| kit_store::js::regex($source));
        &*PATTERN
    }};
}
pub(crate) use pattern;

fn beginning(title: &str) -> &str {
    trim(title.strip_suffix('…').unwrap_or(title))
}

/// Whether [`shown`] needs the ticket's text.
pub fn may_be_cut(title: &str) -> bool {
    title.ends_with('…') || utf16_len(beginning(title)) >= CUT_FROM
}

fn first_paragraph(body: &str) -> String {
    let lines = body.strip_prefix('\u{feff}').unwrap_or(body).split('\n').map(trim);
    let is_heading = |line: &str| {
        let text = line.trim_start_matches('#');
        (1..=6).contains(&(line.len() - text.len())) && text.starts_with(is_space)
    };
    lines.skip_while(|line| line.is_empty() || is_heading(line)).take_while(|line| !line.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The stored title, or the first sentence of the text when the title is a cut-off beginning of it.
pub fn shown(title: &str, body: &str) -> String {
    let start = beginning(title);
    if !may_be_cut(title) {
        return title.to_string();
    }
    let paragraph = first_paragraph(body);
    if paragraph.len() <= start.len() || !paragraph.starts_with(start) {
        return title.to_string();
    }
    let sentence = pattern!(r"^([^\n\r]+?[.!?])(?:\s|$)").captures(&paragraph).map(|found| found[1].to_string());
    sentence.into_iter().chain([paragraph]).find(|text| utf16_len(text) <= MOST_SHOWN).unwrap_or_else(|| title.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_cut_beginning_of_the_text_is_replaced() {
        let sentence = format!("{} ends here.", "word ".repeat(24).trim_end());
        let body = format!("## Description\r\n\r\n{sentence}\r\nThe next line. And more\r\n\r\nLater.");
        let cut: String = sentence.chars().take(110).collect();
        assert_eq!(shown(&cut, &body), sentence);
        assert_eq!(shown("word word…", &body), sentence);
        assert_eq!(shown("word word", &body), "word word");
        assert_eq!(shown(&format!("other {cut}"), &body), format!("other {cut}"));
        assert_eq!(shown(&sentence, &sentence), sentence);
        let long = "x".repeat(400);
        assert_eq!(shown(&cut_of(&long), &long), cut_of(&long));
    }

    fn cut_of(text: &str) -> String {
        text.chars().take(120).collect()
    }
}
