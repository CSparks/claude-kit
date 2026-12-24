//! Which commands are proved to name nothing outside the folder they are read in. Every word has to have one plain
//! shape; whatever else a command holds, it is not used.

/// What a plain part of a path holds beside letters and digits; a dot only between two of those.
const PUNCTUATION: &str = "_-=,:@+";
const HTTPS: &str = "https://";

fn is_part(part: &str) -> bool {
    let letters: Vec<char> = part.chars().collect();
    let alphanumeric = |at: Option<usize>| at.and_then(|i| letters.get(i)).is_some_and(char::is_ascii_alphanumeric);
    !part.is_empty()
        && letters.iter().enumerate().all(|(i, c)| match c {
            '.' => alphanumeric(i.checked_sub(1)) && alphanumeric(Some(i + 1)),
            c => c.is_ascii_alphanumeric() || PUNCTUATION.contains(*c),
        })
}

/// A lone letter before a `:`, at the start or behind a sign, as in `D:x` or `X=D:x`.
fn names_a_drive(word: &str) -> bool {
    let bytes = word.as_bytes();
    let letter = |i: usize| bytes[i].is_ascii_alphabetic() && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric());
    bytes.iter().enumerate().any(|(i, b)| *b == b':' && i > 0 && letter(i - 1))
}

/// A relative path or an ordinary word: `.`, or parts joined by `/`, led by `./` or not. No drive, no path after a
/// `:` or `=`, and a flag holds neither a `/` nor a `:`.
fn is_relative(word: &str) -> bool {
    if word == "." {
        return true;
    }
    let path = word.strip_prefix("./").unwrap_or(word);
    let glued = word.starts_with('-') && word.contains(['/', ':']);
    let mut parts = path.split('/').peekable();
    let mut whole = true;
    while let Some(part) = parts.next() {
        let leads_on = parts.peek().is_none() || part.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        whole = whole && is_part(part) && leads_on;
    }
    whole && !glued && !names_a_drive(path)
}

/// `https://`, a host of letters, digits, `-` and single dots, then plain parts.
fn is_web(word: &str) -> bool {
    let Some(address) = word.strip_prefix(HTTPS) else { return false };
    let mut parts = address.split('/');
    let host = parts.next().unwrap_or_default();
    is_part(host) && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.') && parts.all(is_part)
}

/// The word without the one pair of quotes around all of it.
fn unquoted(word: &str) -> &str {
    ['"', '\''].iter().find_map(|&q| word.strip_prefix(q)?.strip_suffix(q)).unwrap_or(word)
}

pub(crate) fn stays_inside(command: &str) -> bool {
    command.split_ascii_whitespace().map(unquoted).all(|word| is_relative(word) || is_web(word))
}
