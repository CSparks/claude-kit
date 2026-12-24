//! Drops the bodies of quoted heredocs from a shell line. A heredoc whose delimiter is quoted is literal data, so its
//! text must not be parsed as shell; a body stays when its reader could run it or pass it on. A PowerShell single-quoted
//! here-string given to a data consumer is cut the same way and left as an empty string.

use crate::data_command::is_data_command;
use crate::js::{self, u};
use crate::shell_lexer::{lex, LexOptions, TokenKind};

/// True when the command the line so far ends in takes its arguments and stdin as data: by the cut at the last operator
/// and by the lexer's words, both.
fn reads_as_data(line_so_far: &[u16]) -> bool {
    let line = js::string(line_so_far);
    let last = line.rsplit(['|', ';', '&']).next().unwrap_or("");
    let words: Vec<&str> = js::split_space(last).collect();
    if !is_data_command(&words) {
        return false;
    }
    let tokens = lex(&line, LexOptions::shell("bash")).tokens;
    let from = tokens.iter().rposition(|t| matches!(t.kind, TokenKind::Op | TokenKind::Open)).map_or(0, |i| i + 1);
    let words: Vec<&str> =
        tokens[from..].iter().filter(|t| t.kind == TokenKind::Word && !t.redirect).map(|t| t.raw.as_str()).collect();
    words.is_empty() || is_data_command(&words)
}

/// The physical lines around `at` that a trailing backslash joins into one.
fn logical_line(cmd: &[u16], at: usize) -> &[u16] {
    let continued = |newline: usize| newline > 0 && js::is(cmd, newline - 1, b'\\');
    let mut start = at;
    while start > 0 && !(js::is(cmd, start - 1, b'\n') && !continued(start - 1)) {
        start -= 1;
    }
    let mut end = at;
    while end < cmd.len() && !(js::is(cmd, end, b'\n') && !continued(end)) {
        end += 1;
    }
    js::slice(cmd, start, end)
}

/// True when the line hands text on: an unquoted pipe or a process substitution, or a quote it leaves open.
fn hands_on(line: &[u16]) -> bool {
    let mut quote = 0u16;
    let mut i = 0;
    while i < line.len() {
        let c = line[i];
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if c == u(b'\\') {
            i += 1;
        } else if c == u(b'"') || c == u(b'\'') {
            quote = c;
        } else if c == u(b'|') {
            if js::is(line, i + 1, b'|') {
                i += 1;
            } else if js::at(line, i as isize - 1) != Some(u(b'>')) {
                return true;
            }
        } else if (c == u(b'>') || c == u(b'<')) && js::is(line, i + 1, b'(') {
            return true;
        }
        i += 1;
    }
    quote != 0
}

/// True when PowerShell text ends with a brace, parenthesis or bracket unclosed, glued to a word or not, or inside a
/// quote. Quoted and commented characters open nothing.
fn powershell_open(head: &[u16]) -> bool {
    let (mut depth, mut quote, mut i) = (0i64, 0u16, 0);
    while i < head.len() {
        let c = head[i];
        if quote != 0 {
            if c == quote {
                quote = 0;
            } else if quote == u(b'"') && c == u(b'`') {
                i += 1;
            }
        } else if c == u(b'`') {
            i += 1;
        } else if js::starts_with(head, i, "<#") {
            i = (i + 2..head.len()).find(|&j| js::starts_with(head, j, "#>")).map_or(head.len(), |j| j + 1);
        } else if c == u(b'#') && (i == 0 || js::in_set(head[i - 1], " \t\n;|&({")) {
            i = js::find(head, b'\n', i).unwrap_or(head.len()).saturating_sub(1);
        } else if js::in_set(c, "\"'") {
            quote = c;
        } else if js::in_set(c, "({[") {
            depth += 1;
        } else if js::in_set(c, ")}]") {
            depth -= 1;
        }
        i += 1;
    }
    depth > 0 || quote != 0
}

/// True when what stands after a here-string's closer can take it: the rest of its logical line hands text on, or the
/// next line opens with a pipe.
fn takes_on(cmd: &[u16], end: usize) -> bool {
    let continued = |newline: usize| {
        let before = js::slice(cmd, end, newline);
        let before = before.strip_suffix(&[u(b'\r')]).unwrap_or(before);
        before.last() == Some(&u(b'`'))
    };
    let mut stop = end;
    while stop < cmd.len() && !(js::is(cmd, stop, b'\n') && !continued(stop)) {
        stop += 1;
    }
    let next = js::string(js::slice(cmd, stop, cmd.len()));
    hands_on(js::slice(cmd, end, stop)) || next.trim_start().starts_with('|')
}

/// True when the text ends inside a group, a substitution or a compound command.
fn in_open_construct(head: &[u16]) -> bool {
    let (mut brackets, mut braces, mut compounds) = (0i64, 0i64, 0i64);
    let mut command_start = true;
    for token in lex(&js::string(head), LexOptions::shell("bash")).tokens {
        match token.kind {
            TokenKind::Open => brackets += 1,
            TokenKind::Close => brackets -= 1,
            TokenKind::Word if token.raw == "{" => braces += 1,
            TokenKind::Word if token.raw == "}" => braces -= 1,
            TokenKind::Word if command_start => match token.raw.as_str() {
                "if" | "for" | "while" | "until" | "case" | "select" => compounds += 1,
                "fi" | "done" | "esac" => compounds -= 1,
                _ => {}
            },
            _ => {}
        }
        command_start = match token.kind {
            TokenKind::Op | TokenKind::Open | TokenKind::Close => true,
            TokenKind::Word => matches!(token.raw.as_str(), "then" | "do" | "else" | "!" | "{" | "time"),
            TokenKind::Comment => command_start,
            TokenKind::Redirect | TokenKind::Heredoc => false,
        };
    }
    brackets > 0 || braces > 0 || compounds > 0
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

fn cut(cmd: &[u16], powershell: bool) -> Option<Vec<u16>> {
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
        if c == u(b'#') && prev.is_none_or(|p| js::in_set(p, " \t\n;|&(")) {
            let stop = js::find(cmd, b'\n', i).unwrap_or(cmd.len());
            out.extend_from_slice(js::slice(cmd, i, stop));
            i = stop;
            continue;
        }
        if powershell && c == u(b'@') && prev.is_none_or(js::is_space_unit) {
            if let Some(end) = here_string_end(cmd, i) {
                if reads_as_data(js::slice(&out, line_start, out.len()))
                    && !takes_on(cmd, end)
                    && !powershell_open(&out)
                {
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
                if !piped
                    && reads_as_data(js::slice(&out, line_start, out.len()))
                    && !hands_on(logical_line(cmd, i))
                    && !in_open_construct(&out)
                {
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

/// The command with the body and terminator lines of each `<<'WORD'` / `<<"WORD"` removed. A here-string is cut only
/// when `shell` is `powershell`.
pub fn inert_text(cmd: &str, shell: &str) -> String {
    if !cmd.contains("<<") && !cmd.contains("@'") {
        return cmd.to_string();
    }
    match cut(&js::units(cmd), shell == "powershell") {
        Some(out) if !still_ambiguous(&out) && !unclosed_quote(&out) => js::string(&out),
        _ => cmd.to_string(),
    }
}
