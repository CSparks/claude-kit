//! Where a shell heredoc body lives inside a command string (hooks/lib/heredoc.mjs). Offsets are UTF-16 units.

use std::sync::LazyLock;

use regex::Regex;

use crate::js;

use super::pattern;

static OPERATOR: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r#"<<(-?)[{space}]*(?:'([^']*)'|"([^"]*)"|([A-Za-z_][A-Za-z0-9_]*))"#, space = js::SPACE_CLASS))
});

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Body {
    pub delimiter: String,
    pub body: String,
    /// The offset of the `<<` operator.
    pub at: usize,
    pub start: usize,
    pub end: usize,
}

/// The byte offset of the first newline outside quotes at or after `from`.
fn unquoted_newline(command: &str, from: usize) -> Option<usize> {
    let mut quote = 0u8;
    for (i, &c) in command.as_bytes().iter().enumerate().skip(from) {
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if c == b'"' || c == b'\'' {
            quote = c;
        } else if c == b'\n' {
            return Some(i);
        }
    }
    None
}

fn byte_of(text: &str, unit: usize) -> Option<usize> {
    let mut seen = 0;
    for (byte, c) in text.char_indices() {
        if seen >= unit {
            return Some(byte);
        }
        seen += c.len_utf16();
    }
    (unit <= seen).then_some(text.len())
}

/// The first `<<[-]DELIM` at or after `from`; a missing terminator runs the body to the end of the command.
pub fn heredoc_after(command: &str, from: usize) -> Option<Body> {
    let mut next = byte_of(command, from)?;
    while let Some(m) = OPERATOR.captures_at(command, next) {
        let whole = m.get(0)?;
        next = whole.end();
        if command[..whole.start()].ends_with('<') {
            continue;
        }
        let delimiter = m.get(2).or_else(|| m.get(3)).or_else(|| m.get(4)).map_or("", |d| d.as_str()).to_string();
        let units = |byte: usize| js::unit_index(command, byte);
        let at = units(whole.start());
        let Some(eol) = unquoted_newline(command, whole.end()) else {
            let end = units(command.len());
            return Some(Body { delimiter, body: String::new(), at, start: end, end });
        };
        let tabbed = !m.get(1).map_or("", |d| d.as_str()).is_empty();
        let lines: Vec<&str> = command[eol + 1..].split('\n').collect();
        let strip = |line: &str| {
            let line = if tabbed { line.trim_start_matches('\t') } else { line };
            line.strip_suffix('\r').unwrap_or(line).to_string()
        };
        let stop = lines.iter().position(|line| strip(line) == delimiter).unwrap_or(lines.len());
        let body = lines[..stop].join("\n");
        let start = units(eol + 1);
        let end = start + body.encode_utf16().count();
        return Some(Body { delimiter, body, at, start, end });
    }
    None
}
