//! A ticket's notes cut into entries, and the names a comment calls.

#[derive(PartialEq, Debug, Clone)]
pub struct Entry {
    /// Who wrote it and when, as `Name 2026-11-13 (aside)` before the first colon; empty when it does not start so.
    pub label: String,
    pub body: String,
}

/// The longest name a label starts with.
const NAME_LENGTH: usize = 41;
const FENCE: &str = "```";

/// True for a line that belongs to the entry above it: a list, a quote, a heading, a fence or anything set in.
fn continues(line: &str) -> bool {
    let text = line.trim_start();
    let is_set_in = line.chars().take_while(|c| c.is_whitespace()).count() >= 2 && !text.is_empty();
    let digits = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let after_mark = text.strip_prefix(['-', '*', '+']).or_else(|| digits.strip_prefix(['.', ')']).filter(|_| digits.len() < text.len()));
    let after_hashes = line.trim_start_matches('#');
    let is_heading = (1..=6).contains(&(line.len() - after_hashes.len())) && after_hashes.starts_with(char::is_whitespace);
    is_set_in || after_mark.is_some_and(|rest| rest.starts_with(char::is_whitespace)) || line.starts_with('>') || is_heading || line.starts_with(FENCE)
}

/// What follows when `text` has the shape, where `0` stands for a digit.
fn after_shape<'a>(text: &'a str, shape: &str) -> Option<&'a str> {
    let part = text.get(..shape.len())?;
    let fits = part.chars().zip(shape.chars()).all(|(c, wanted)| if wanted == '0' { c.is_ascii_digit() } else { c == wanted });
    fits.then(|| &text[shape.len()..])
}

/// The label and the body of an entry that starts with a name and a date.
fn labelled(body: &str) -> Option<(&str, &str)> {
    let is_of_name = |(at, c): (usize, char)| if at == 0 { c.is_ascii_alphabetic() } else { c.is_ascii_alphanumeric() || " _.-".contains(c) };
    let name = body.char_indices().take_while(|letter| is_of_name(*letter)).take(NAME_LENGTH + 1).filter(|(at, c)| *at > 0 && *c == ' ').map(|(at, _)| at);
    name.into_iter().find_map(|end| {
        let mut rest = after_shape(&body[end..], " 0000-00-00")?;
        rest = after_shape(rest, " 00:00").unwrap_or(rest);
        rest = rest.strip_prefix(" (").and_then(|aside| aside.split_once(')')).map_or(rest, |(_, after)| after);
        let label = &body[..body.len() - rest.len()];
        let text = rest.strip_prefix(':')?;
        text.starts_with(char::is_whitespace).then(|| (label, text.trim_start()))
    })
}

pub fn entries(notes: &str) -> Vec<Entry> {
    let (mut bodies, mut is_open, mut is_fenced): (Vec<String>, bool, bool) = (Vec::new(), false, false);
    for line in notes.split('\n') {
        if line.trim().starts_with(FENCE) {
            is_fenced = !is_fenced;
        }
        if !is_fenced && line.trim().is_empty() {
            is_open = false;
            continue;
        }
        match bodies.last_mut() {
            Some(body) if is_open && (is_fenced || continues(line)) => body.extend(["\n", line]),
            _ => bodies.push(line.to_string()),
        }
        is_open = true;
    }
    let entry = |body: String| match labelled(&body) {
        Some((label, text)) => Entry { label: label.to_string(), body: text.to_string() },
        None => Entry { label: String::new(), body },
    };
    bodies.into_iter().map(entry).collect()
}

/// The text with every name it calls in bold, for a reader of markdown.
pub fn with_names_marked(text: &str) -> String {
    let (mut out, mut rest, mut starts_word) = (String::new(), text, true);
    while let Some(c) = rest.chars().next() {
        let name = if starts_word && c == '@' { rest[1..].find(|c: char| !(c.is_ascii_alphanumeric() || "_-".contains(c))).unwrap_or(rest.len() - 1) } else { 0 };
        if name > 0 {
            out.push_str(&format!("**{}**", &rest[..=name]));
            rest = &rest[name + 1..];
            starts_word = false;
            continue;
        }
        out.push(c);
        starts_word = c.is_whitespace();
        rest = &rest[c.len_utf8()..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(notes: &str) -> Vec<(String, String)> {
        entries(notes).into_iter().map(|entry| (entry.label, entry.body)).collect()
    }

    fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        expected.iter().map(|(label, body)| (label.to_string(), body.to_string())).collect()
    }

    #[test]
    fn each_line_that_does_not_go_on_is_an_entry() {
        let notes = "Ann Lee 2026-11-13 10:05 (aside): first: part\n- a point\n  1. set in\nBob 2026-11-14: second\n\n- a list of its own\n> quoted\n# head\nplain";
        let expected = [("Ann Lee 2026-11-13 10:05 (aside)", "first: part\n- a point\n  1. set in"), ("Bob 2026-11-14", "second"), ("", "- a list of its own\n> quoted\n# head"), ("", "plain")];
        assert_eq!(told(notes), pairs(&expected));
        assert_eq!(told("a\n```\n\ncode\n```\nb"), pairs(&[("", "a\n```\n\ncode\n```"), ("", "b")]));
        for plain in ["2026-11-14: no name", "Ann 2026-11-14 said: x", "Ann 2026-11-14:x", "Änn 2026-11-14: x", "-5 degrees", "#5 is next"] {
            assert_eq!(told(plain), pairs(&[("", plain)]), "{plain}");
        }
        assert!(told("").is_empty());
    }

    #[test]
    fn only_a_name_at_the_start_of_a_word_is_marked() {
        assert_eq!(with_names_marked("@ann and @b-b, not a@c.d or @ or ü @ann"), "**@ann** and **@b-b**, not a@c.d or @ or ü **@ann**");
    }
}
