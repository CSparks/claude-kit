//! Drops the bodies of quoted heredocs from a shell line. A heredoc whose delimiter is quoted is literal data, so its
//! text must not be parsed as shell; a body stays when its reader could run it or pass it on. A PowerShell single-quoted
//! here-string given to a data consumer is cut the same way and left as an empty string.

use crate::data_command::is_data_command;
use crate::js::{self, u};

/// True when the command the line so far ends in takes its arguments and stdin as data.
fn reads_as_data(line_so_far: &[u16]) -> bool {
    let line = js::string(line_so_far);
    let last = line.rsplit(['|', ';', '&']).next().unwrap_or("");
    let words: Vec<&str> = js::split_space(last).collect();
    is_data_command(&words)
}

fn unclosed_quote(text: &[u16]) -> bool {
    let mut quote = 0u16;
    for &c in text {
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if c == u(b'"') || c == u(b'\'') {
            quote = c;
        }
    }
    quote != 0
}

/// The index after the closing `'@` of the single-quoted here-string opened at `at`.
fn here_string_end(cmd: &[u16], at: usize) -> Option<usize> {
    if !js::starts_with(cmd, at, "@'") {
        return None;
    }
    let mut i = at + 2;
    while js::is(cmd, i, b' ') || js::is(cmd, i, b'\t') {
        i += 1;
    }
    if js::is(cmd, i, b'\r') {
        i += 1;
    }
    if !js::is(cmd, i, b'\n') {
        return None;
    }
    let body = i + 1;
    if js::starts_with(cmd, body, "'@") {
        return Some(body + 2);
    }
    (body..cmd.len()).find(|&j| js::starts_with(cmd, j, "\n'@")).map(|j| j + 3)
}

struct Opener {
    length: usize,
    dash: bool,
    word: Vec<u16>,
}

/// A `<<` or `<<-` with a quoted delimiter that a blank, an operator or the end follows.
fn opener(cmd: &[u16], at: usize) -> Option<Opener> {
    let mut i = at + 2;
    let dash = js::is(cmd, i, b'-');
    if dash {
        i += 1;
    }
    while js::is(cmd, i, b' ') || js::is(cmd, i, b'\t') {
        i += 1;
    }
    let quote = *cmd.get(i).filter(|&&c| c == u(b'\'') || c == u(b'"'))?;
    let from = i + 1;
    let close = (from..cmd.len()).find(|&j| cmd[j] == quote || cmd[j] == u(b'\n'))?;
    if cmd[close] != quote || close == from {
        return None;
    }
    let end = close + 1;
    if cmd.get(end).is_some_and(|&c| !js::is_space_unit(c) && !js::in_set(c, ";|&)<>")) {
        return None;
    }
    Some(Opener { length: end - at, dash, word: cmd[from..close].to_vec() })
}

/// The index after the terminator line of the body starting at `from`; `None` when no line ends it.
fn skip_body(cmd: &[u16], from: usize, word: &[u16], dash: bool) -> Option<usize> {
    let mut i = from;
    while i < cmd.len() {
        let end = js::find(cmd, b'\n', i);
        let line = js::slice(cmd, i, end.unwrap_or(cmd.len()));
        i = end.map_or(cmd.len(), |end| end + 1);
        let tabs = if dash { line.iter().take_while(|&&c| c == u(b'\t')).count() } else { 0 };
        if line[tabs..] == *word {
            return Some(i);
        }
    }
    None
}

fn cut(cmd: &[u16]) -> Option<Vec<u16>> {
    let mut out: Vec<u16> = Vec::new();
    let mut quote = 0u16;
    let mut line_start = 0;
    let mut pending: Vec<(Vec<u16>, bool)> = Vec::new();
    let mut i = 0;
    while i < cmd.len() {
        let c = cmd[i];
        let prev = js::at(cmd, i as isize - 1);
        if quote != 0 {
            out.push(c);
            if c == quote {
                quote = 0;
            }
            i += 1;
            continue;
        }
        if c == u(b'\\') {
            out.extend_from_slice(js::slice(cmd, i, i + 2));
            i += 2;
            continue;
        }
        if c == u(b'"') || c == u(b'\'') {
            quote = c;
            out.push(c);
            i += 1;
            continue;
        }
        if c == u(b'#') && prev.is_none_or(|p| js::is_space_unit(p) || js::in_set(p, ";|&(")) {
            let stop = js::find(cmd, b'\n', i).unwrap_or(cmd.len());
            out.extend_from_slice(js::slice(cmd, i, stop));
            i = stop;
            continue;
        }
        if c == u(b'@') && prev.is_none_or(js::is_space_unit) {
            if let Some(end) = here_string_end(cmd, i) {
                if reads_as_data(js::slice(&out, line_start, out.len())) {
                    out.extend([u(b'\''), u(b'\'')]);
                    i = end;
                    continue;
                }
            }
        }
        if c == u(b'<') && js::is(cmd, i + 1, b'<') && prev != Some(u(b'<')) && !js::is(cmd, i + 2, b'<') {
            if let Some(found) = opener(cmd, i) {
                let line_end = js::find(cmd, b'\n', i).unwrap_or(cmd.len());
                let piped = js::slice(cmd, i + found.length, line_end).contains(&u(b'|'));
                if !piped && reads_as_data(js::slice(&out, line_start, out.len())) {
                    out.extend_from_slice(js::slice(cmd, i, i + found.length));
                    i += found.length;
                    pending.push((found.word, found.dash));
                    continue;
                }
            }
        }
        out.push(c);
        i += 1;
        if c == u(b'\n') {
            line_start = out.len();
            for (word, dash) in pending.drain(..) {
                i = skip_body(cmd, i, &word, dash)?;
            }
        }
    }
    pending.is_empty().then_some(out)
}

/// A `$` before a quote, or a backslash or backtick before one.
fn still_ambiguous(text: &[u16]) -> bool {
    text.windows(2).any(|w| js::in_set(w[0], "$\\`") && js::in_set(w[1], "\"'"))
}

/// The command with the body and terminator lines of each `<<'WORD'` / `<<"WORD"` removed.
pub fn inert_text(cmd: &str) -> String {
    if !cmd.contains("<<") && !cmd.contains("@'") {
        return cmd.to_string();
    }
    match cut(&js::units(cmd)) {
        Some(out) if !still_ambiguous(&out) && !unclosed_quote(&out) => js::string(&out),
        _ => cmd.to_string(),
    }
}
