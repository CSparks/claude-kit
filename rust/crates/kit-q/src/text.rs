//! Text as the JavaScript measured it: lengths in UTF-16 units, lines that end at `\n`.

use kit_base::jstext;

/// The first `units` UTF-16 units; a character cut in half becomes U+FFFD, as it does when it is printed.
pub fn first_units(text: &str, units: usize) -> String {
    let mut left = units;
    let mut out = String::new();
    for c in text.chars() {
        if left == 0 {
            break;
        }
        if c.len_utf16() > left {
            out.push('\u{FFFD}');
            break;
        }
        left -= c.len_utf16();
        out.push(c);
    }
    out
}

pub fn units(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

const LINE_CLIP: usize = 160;

/// A line shortened for an answer.
pub fn clip(text: &str) -> String {
    if units(text) > LINE_CLIP { first_units(text, LINE_CLIP - 1) + "…" } else { text.to_string() }
}

/// The lines of a file; the newline ending it starts no line.
pub fn split_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines
}

pub fn trim_end(text: &str) -> &str {
    text.trim_end_matches(jstext::is_space)
}

/// The words of a text, split at white space.
pub fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(jstext::is_space).filter(|word| !word.is_empty())
}

/// `n` as JavaScript prints it.
pub fn seconds(ms: f64) -> String {
    format!("{} s", jstext::number_text(ms / 1000.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_measured_in_utf16_units() {
        assert_eq!(clip(&"a".repeat(160)).len(), 160);
        assert_eq!(clip(&"a".repeat(161)), "a".repeat(159) + "…");
        assert_eq!(first_units("a\u{1F600}b", 2), "a\u{FFFD}");
        assert_eq!(first_units("a\u{1F600}b", 3), "a\u{1F600}");
    }

    #[test]
    fn the_last_newline_starts_no_line() {
        assert_eq!(split_lines("a\nb\n"), ["a", "b"]);
        assert_eq!(split_lines(""), Vec::<&str>::new());
        assert_eq!(split_lines("\n\n"), ["", ""]);
    }
}
