//! One forward scan of a source text for its strings, regex literals and comments, blanked to spaces
//! (hooks/lib/code-only.mjs). Newlines stay and every character keeps its place, counted in `char`s.

const REGEX_AFTER_WORDS: [&str; 9] = ["return", "case", "typeof", "in", "of", "delete", "void", "do", "else"];
const REGEX_AFTER_MARKS: &str = "=(,[{;:!&|?+-*%<>^~";

/// True for a `${...}` that closes on its own line and holds no nested template, brace or comment.
fn flat_interpolation(src: &[char], at: usize) -> bool {
    let mut i = at + 2;
    while i < src.len() {
        match src[i] {
            '}' => return true,
            '`' | '{' | '\n' => return false,
            quote @ ('\'' | '"') => {
                i += 1;
                loop {
                    match src.get(i) {
                        Some('\\') => i += 2,
                        Some(&c) if c == quote => break,
                        Some('\n' | '`' | '{' | '}') | None => return false,
                        Some(_) => i += 1,
                    }
                }
                i += 1;
            }
            '/' if matches!(src.get(i + 1), Some('/' | '*')) => return false,
            _ => i += 1,
        }
    }
    false
}

/// The end of the regex literal opening at `at`, when it closes on its line.
fn regex_end(src: &[char], at: usize) -> Option<usize> {
    let mut i = at + 1;
    let mut in_class = false;
    while i < src.len() && src[i] != '\n' {
        match src[i] {
            '\\' => i += 1,
            '[' => in_class = true,
            ']' => in_class = false,
            '/' if !in_class => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

fn blank(out: &mut [char], from: usize, to: usize) {
    let to = to.min(out.len());
    for c in out.iter_mut().take(to).skip(from).filter(|c| **c != '\n') {
        *c = ' ';
    }
}

/// The blanked text, and whether the scanner lost its place: a string that never closed or crossed a line, or an
/// interpolation the flat reading cannot vouch for.
fn scan(text: &str, keep_comments: bool, hash_and_dash: bool) -> (String, bool) {
    let src: Vec<char> = text.chars().collect();
    let mut out = src.clone();
    let n = src.len();
    let mut lost = false;
    let mut i = 0;
    let mut prev = '(';
    let mut word = String::new();
    let at = |i: usize| src.get(i).copied().unwrap_or('\0');
    while i < n {
        let c = src[i];
        let d = at(i + 1);
        if matches!(c, '"' | '\'' | '`') {
            i += 1;
            while i < n && src[i] != c {
                if src[i] == '\\' {
                    blank(&mut out, i, i + 2);
                    i += 2;
                    continue;
                }
                lost |= src[i] == '\n' && c != '`';
                lost |= c == '`' && src[i] == '$' && at(i + 1) == '{' && !flat_interpolation(&src, i);
                blank(&mut out, i, i + 1);
                i += 1;
            }
            lost |= i >= n;
            i += 1;
            prev = c;
            continue;
        }
        let line_comment = c == '/' && d == '/';
        let regex_start = c == '/' && d != '*' && !line_comment && (REGEX_AFTER_MARKS.contains(prev) || REGEX_AFTER_WORDS.contains(&word.as_str()));
        if let Some(mut end) = regex_start.then(|| regex_end(&src, i)).flatten() {
            while at(end + 1).is_ascii_lowercase() {
                end += 1;
            }
            blank(&mut out, i, end + 1);
            i = end + 1;
            prev = ')';
            continue;
        }
        if line_comment || (hash_and_dash && (c == '#' || (c == '-' && d == '-'))) {
            let end = (i..n).find(|&k| src[k] == '\n').unwrap_or(n);
            if !keep_comments {
                blank(&mut out, i, end);
            }
            i = end;
            continue;
        }
        if c == '/' && d == '*' {
            let end = (i + 2..n).find(|&k| src[k] == '*' && at(k + 1) == '/').map_or(n, |k| k + 2);
            if !keep_comments {
                blank(&mut out, i, end);
            }
            i = end;
            continue;
        }
        if !c.is_whitespace() {
            prev = c;
        }
        if c.is_ascii_alphabetic() || c == '_' || c == '$' {
            word.push(c);
        } else if !c.is_whitespace() {
            word.clear();
        }
        i += 1;
    }
    (out.into_iter().collect(), lost)
}

/// Every string, regex and comment blanked.
pub fn code_only(source: &str) -> String {
    scan(source, false, true).0
}

/// JS/TS source with string and regex contents blanked and comments kept; `None` when the scanner lost its place.
pub fn strings_blanked(source: &str) -> Option<String> {
    let (text, lost) = scan(source, true, false);
    (!lost).then_some(text)
}
