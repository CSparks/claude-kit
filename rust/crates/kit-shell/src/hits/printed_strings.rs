//! Blanks the content of the quoted strings a PowerShell line only prints: their words are no commands.
//!
//! Proven: a statement outside every bracket, with no pipe or `&` on either side, that is a bare string (alone or as the
//! format of `-f`) or a print command over strings. A double-quoted string holding `$(` stays. A line with a comment, a
//! here-string, a stop-parsing token, a typographic quote, a definition or alias that could rename a print command, or
//! unmatched quotes or brackets is returned unchanged.

use std::sync::LazyLock;

use regex::Regex;

use crate::js;

// Every pattern matches the line lower-cased in ASCII, which keeps byte positions.
const STRING: &str = r#"(?:'(?:[^']|'')*'|"(?:[^"`]|`[\s\S]|"")*")"#;
const FILLER: char = 'x';

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

fn fancy(source: &str) -> fancy_regex::Regex {
    fancy_regex::Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static UNREAD: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fancy("@[\"']|--%|[\u{2018}-\u{201f}]|(?<![a-z0-9_-])(?:function|filter|set-alias|new-alias|sal|nal)(?![a-z0-9_-])")
});
static BARE: LazyLock<Regex> = LazyLock::new(|| {
    let s = js::SPACE_CLASS;
    pattern(&format!(r"^[{s}]*(?P<head>{STRING})(?:[{s}]+-f[{s}]+(?P<rest>[\s\S]+?))?[{s}]*$"))
});
static PRINT: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    let s = js::SPACE_CLASS;
    let option = format!(r"-nonewline|-(?:foreground|background)color[{s}]+[a-z]+");
    fancy(&format!(
        r"^[{s}]*(?:write-output|write-host|echo|printf)(?:[{s}]*,?[{s}]*(?<![a-z0-9_-])(?:{STRING}|{option}))+[{s}]*$"
    ))
});
static EACH_STRING: LazyLock<Regex> = LazyLock::new(|| pattern(STRING));
/// After `-f`: another operator, a script block or a redirect may hand the string on.
static HANDS_ON: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"[{{}}<>]|[{}]-[A-Za-z]", js::SPACE_CLASS)));

/// A top-level statement as a byte range, and the separator around it.
struct Statement {
    from: usize,
    to: usize,
    before: char,
    after: char,
}

fn statements(text: &str) -> Option<Vec<Statement>> {
    let mut out = Vec::new();
    let mut open = Vec::new();
    let mut quote = None;
    let mut from = 0;
    let mut before = ';';
    let mut cut = |at: usize, separator: char, width: usize| {
        out.push(Statement { from, to: at, before, after: separator });
        from = at + width;
        before = separator;
    };
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '`' && quote != Some('\'') {
            chars.next();
            continue;
        }
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '#' => return None,
            '(' => open.push(')'),
            '{' => open.push('}'),
            '[' => open.push(']'),
            ')' | '}' | ']' => {
                if open.pop() != Some(c) {
                    return None;
                }
            }
            ';' | '\n' if open.is_empty() => cut(i, ';', 1),
            '|' | '&' if open.is_empty() => {
                let doubled = chars.next_if(|&(_, next)| next == c).is_some();
                cut(i, if doubled { ';' } else { c }, if doubled { 2 } else { 1 });
            }
            _ => {}
        }
    }
    if quote.is_some() || !open.is_empty() {
        return None;
    }
    cut(text.len(), ';', 0);
    Some(out)
}

/// The byte spans inside the quotes of the strings one statement prints, `from` the statement's start in the line.
fn printed(text: &str, from: usize) -> Vec<(usize, usize)> {
    let lower = text.to_ascii_lowercase();
    let spans = |range: std::ops::Range<usize>| {
        EACH_STRING
            .find_iter(&text[range.clone()])
            .filter(|found| !(found.as_str().starts_with('"') && found.as_str().contains("$(")))
            .map(|found| (from + range.start + found.start() + 1, from + range.start + found.end() - 1))
            .collect::<Vec<_>>()
    };
    if let Some(bare) = BARE.captures(&lower) {
        let hands_on = bare.name("rest").is_some_and(|rest| HANDS_ON.is_match(&text[rest.range()]));
        return match bare.name("head") {
            Some(head) if !hands_on => spans(head.range()),
            _ => Vec::new(),
        };
    }
    // A pattern that gives up leaves the strings judged.
    if PRINT.is_match(&lower).unwrap_or(false) {
        spans(0..text.len())
    } else {
        Vec::new()
    }
}

/// A statement that starts a line with `|` continues the pipeline of the one before it.
fn piped_on(list: &[Statement], index: usize, text: &str) -> bool {
    let blank = |part: &Statement| js::trim(&text[part.from..part.to]).is_empty();
    list[index + 1..].iter().find(|part| !blank(part) || part.after == '|').is_some_and(blank)
}

/// The command with each proven printed string's content replaced, same length in UTF-16 units.
pub fn mask_printed_strings(command: &str, shell: &str) -> String {
    let lower = command.to_ascii_lowercase();
    if shell != "powershell" || UNREAD.is_match(&lower).unwrap_or(true) {
        return command.to_string();
    }
    let list = statements(command).unwrap_or_default();
    let mut out = String::new();
    let mut done = 0;
    for (index, part) in list.iter().enumerate() {
        if part.before != ';' || part.after != ';' || piped_on(&list, index, command) {
            continue;
        }
        for (from, to) in printed(&command[part.from..part.to], part.from) {
            out.push_str(&command[done..from]);
            for c in command[from..to].chars() {
                if c == '\r' || c == '\n' {
                    out.push(c);
                } else {
                    out.extend(std::iter::repeat_n(FILLER, c.len_utf16()));
                }
            }
            done = to;
        }
    }
    out.push_str(&command[done..]);
    out
}
