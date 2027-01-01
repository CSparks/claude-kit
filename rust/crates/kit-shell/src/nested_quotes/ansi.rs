//! What bash makes of a `$'...'` string.

/// The escapes of one letter that stand for a control character.
const LETTERS: [(char, u8); 9] =
    [('a', 7), ('b', 8), ('e', 27), ('E', 27), ('f', 12), ('n', b'\n'), ('r', b'\r'), ('t', b'\t'), ('v', 11)];
const CONTROL_BITS: u8 = 0x1f;
const DELETE: u8 = 0x7f;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Ansi {
    /// Its text, and the bytes it takes from its opening quote to past its closing one.
    Text(String, usize),
    Unclosed,
    /// An escape bash may read in more than one way.
    Unsure,
}

/// Where the quote that closes the one `text` starts with stands.
fn closing_quote(text: &str) -> Option<usize> {
    let mut chars = text.char_indices().skip(1);
    while let Some((at, c)) = chars.next() {
        match c {
            '\'' => return Some(at),
            '\\' => _ = chars.next()?,
            _ => {}
        }
    }
    None
}

/// The number the first digits of `text` write, at most `most` of them, and how many they are. `None` without a digit.
fn number(text: &str, base: u32, most: usize) -> Option<(u32, usize)> {
    let length = text.chars().take(most).take_while(|c| c.is_digit(base)).count();
    u32::from_str_radix(&text[..length], base).ok().map(|value| (value, length))
}

/// The bytes the escape behind a backslash stands for, and its length. `None` when that is not certain.
fn escape(text: &str) -> Option<(Vec<u8>, usize)> {
    let first = text.chars().next()?;
    if let Some((_, byte)) = LETTERS.iter().find(|(letter, _)| *letter == first) {
        return Some((vec![*byte], 1));
    }
    // A number past a byte loses its upper bits.
    let byte = |(value, length): (u32, usize)| (vec![value as u8], length);
    let letter = |(value, length): (u32, usize)| Some((char::from_u32(value)?.to_string().into_bytes(), length + 1));
    match first {
        '\\' | '\'' | '"' | '?' => Some((vec![first as u8], 1)),
        '0'..='7' => number(text, 8, 3).map(byte),
        'x' => number(&text[1..], 16, 2).map(byte).map(|(bytes, length)| (bytes, length + 1)),
        'u' => number(&text[1..], 16, 4).and_then(letter),
        'U' => number(&text[1..], 16, 8).and_then(letter),
        'c' => match *text.as_bytes().get(1)? {
            b'?' => Some((vec![DELETE], 2)),
            held if held.is_ascii() && held != b'\\' => Some((vec![held & CONTROL_BITS], 2)),
            _ => None,
        },
        other => Some((format!("\\{other}").into_bytes(), other.len_utf8())),
    }
}

/// Reads the `$'...'` whose quote `text` starts with. A NUL ends its text, as it does in bash.
pub(super) fn ansi_text(text: &str) -> Ansi {
    let Some(end) = closing_quote(text) else { return Ansi::Unclosed };
    let (mut rest, mut read) = (&text[1..end], Vec::new());
    while let Some(at) = rest.find('\\') {
        read.extend_from_slice(&rest.as_bytes()[..at]);
        let Some((bytes, length)) = escape(&rest[at + 1..]) else { return Ansi::Unsure };
        rest = &rest[at + 1 + length..];
        if bytes == [0] {
            rest = "";
            break;
        }
        read.extend(bytes);
    }
    read.extend_from_slice(rest.as_bytes());
    // Bytes that write no character are in no name or option a check looks for.
    Ansi::Text(String::from_utf8_lossy(&read).into_owned(), end + 1)
}

#[cfg(test)]
mod tests {
    use super::{ansi_text, Ansi};

    #[test]
    fn a_string_reads_as_bash_reads_it() {
        for (written, text) in [
            (r#"'it\'s \\ \"\?'"#, "it's \\ \"?"),
            (r"'\x72\155 \u0072\U0000006d'", "rm rm"),
            (r"'\x2dr\x6g'", "-r\u{6}g"),
            (r"'\1012 \x414'", "A2 A4"),
            (r"'\a\b\e\E\f\n\r\t\v'", "\u{7}\u{8}\u{1b}\u{1b}\u{c}\n\r\t\u{b}"),
            (r"'\cA\c?\z'", "\u{1}\u{7f}\\z"),
            (r"'rm\0 x'", "rm"),
            (r"'rm\x00\''", "rm"),
            (r"'rm\c@x'", "rm"),
            (r"'\xe2\x80\x94'", "\u{2014}"),
            (r"'\xffa'", "\u{fffd}a"),
            ("''", ""),
        ] {
            assert_eq!(ansi_text(&format!("{written} 'b'")), Ansi::Text(text.to_string(), written.len()), "{written}");
        }
        for unsure in [r"'\x{72}'", r"'\xg'", r"'\u'", r"'\ud800'", r"'\c\\'", r"'\c'"] {
            assert_eq!(ansi_text(unsure), Ansi::Unsure, "{unsure}");
        }
        for unclosed in ["'a", r"'a\'", r"'a\"] {
            assert_eq!(ansi_text(unclosed), Ansi::Unclosed, "{unclosed}");
        }
    }
}
