//! Joins the lines a shell reads as one. The lexer says where comments and heredocs stand: a line in either does not
//! continue into the next.

use std::borrow::Cow;

use crate::js::{self, u};
use crate::shell_lexer::{lex, LexOptions, TokenKind};
use crate::shell_lexer_spans::{heredoc_delimiter, terminates, Heredoc};
use crate::shell_segments::segments;

/// How many starts inside one continued line are read to its end.
const MOST_STARTS: usize = 16;
const COMMENT: char = '#';

/// What ends a line that goes on.
pub fn mark_of(shell: &str) -> char {
    match shell {
        "powershell" => '`',
        "cmd" => '^',
        _ => '\\',
    }
}

/// Writes the pieces of one continued line joined, and again from each piece below one that may end in a comment, which
/// goes on into none.
fn write_joined(pieces: &[&str], out: &mut String) {
    let starts = (1..pieces.len()).filter(|at| pieces[at - 1].contains(COMMENT));
    for (nth, from) in std::iter::once(0).chain(starts).enumerate() {
        if nth > 0 && !out.ends_with('\n') {
            out.push('\n');
        }
        let rest = &pieces[from..];
        let next_comment = || rest.iter().position(|piece| piece.contains(COMMENT)).map_or(rest.len(), |at| at + 1);
        let end = if nth < MOST_STARTS { rest.len() } else { next_comment() };
        out.extend(rest[..end].iter().copied());
    }
}

/// `text` with each line that an odd run of `mark` ends joined to the next, whatever the quoting. Bash joins at a bare
/// newline only. Where the mark may end a comment the lines below it also stand without it.
pub fn joined_in_doubt(text: &str, mark: char) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pieces: Vec<&str> = Vec::new();
    for line in text.split_inclusive('\n') {
        let body = line.strip_suffix('\n').map(|body| if mark == '\\' { body } else { body.strip_suffix('\r').unwrap_or(body) });
        match body {
            Some(body) if body.chars().rev().take_while(|c| *c == mark).count() % 2 == 1 => pieces.push(&body[..body.len() - mark.len_utf8()]),
            _ => {
                pieces.push(line);
                write_joined(&pieces, &mut out);
                pieces.clear();
            }
        }
    }
    write_joined(&pieces, &mut out);
    out
}

/// The texts to judge for `text`, which a caller that refuses judges each: with its continued lines joined as `shell`
/// joins them, and where the quoting is in doubt as it stands and with them joined blindly.
pub fn readings(text: &str, shell: &str) -> Vec<String> {
    let mark = mark_of(shell);
    if !(text.contains(&format!("{mark}\n")) || text.contains(&format!("{mark}\r\n"))) {
        return vec![text.to_string()];
    }
    let sure = join_continued(text, shell);
    if shell != "cmd" && !sure.unread && !segments(text, shell).ambiguous() {
        return vec![sure.text.into_owned()];
    }
    let blind = joined_in_doubt(text, mark);
    if blind == text { vec![blind] } else { vec![text.to_string(), blind] }
}

pub struct Joined<'a> {
    pub text: Cow<'a, str>,
    /// A line ends in a mark that may or may not continue it: the caller refuses.
    pub unread: bool,
}

enum End {
    Continued,
    Ends,
    Unsure,
}

/// How a physical line, its newline cut, ends.
fn ending(line: &[u16], powershell: bool) -> End {
    let mark = u(if powershell { b'`' } else { b'\\' });
    if line.iter().rev().take_while(|&&c| c == mark).count() % 2 == 0 {
        return End::Ends;
    }
    // A backtick glued to a word escapes the newline into that word instead of ending the line there.
    let alone = line.len() < 2 || js::in_set(line[line.len() - 2], " \t");
    if powershell && !alone { End::Unsure } else { End::Continued }
}

/// Whether a word that starts as `start` goes on inside single quotes, where no mark escapes anything.
fn in_single_quotes(start: &[u16], powershell: bool) -> bool {
    let escape = u(if powershell { b'`' } else { b'\\' });
    let (mut quote, mut escaped) = (None, false);
    for &c in start {
        if std::mem::take(&mut escaped) {
            continue;
        }
        match quote {
            Some(open) if c == open => quote = None,
            Some(open) if open == u(b'\'') => {}
            _ if c == escape => escaped = true,
            None if c == u(b'\'') || c == u(b'"') => quote = Some(c),
            _ => {}
        }
    }
    quote == Some(u(b'\''))
}

/// The text with its continued lines joined: a backslash (a backtick under PowerShell) before a newline. Heredoc bodies
/// and single-quoted texts stand as written.
pub fn join_continued<'a>(text: &'a str, shell: &str) -> Joined<'a> {
    let powershell = shell == "powershell";
    let marked = if powershell { text.contains("`\n") || text.contains("`\r\n") } else { text.contains("\\\n") };
    if !marked {
        return Joined { text: Cow::Borrowed(text), unread: false };
    }
    let source = js::units(text);
    let tokens = lex(text, LexOptions { shell, flat: true, blind: false }).tokens;
    // A quoted word holding a heredoc is a substitution the lexer keeps whole.
    let kept = |at: usize| {
        tokens.iter().any(|t| {
            let holds = || match t.kind {
                TokenKind::Comment => true,
                TokenKind::Word => t.raw.contains("<<") || in_single_quotes(js::slice(&source, t.start, at), powershell),
                _ => false,
            };
            t.start <= at && at < t.end && holds()
        })
    };
    let mut joined: Vec<u16> = Vec::with_capacity(source.len());
    let mut pending: Vec<Heredoc> = Vec::new();
    let (mut at, mut logical, mut in_body, mut unread) = (0, 0, false, false);
    while at < source.len() {
        let newline = js::find(&source, b'\n', at);
        let next = newline.map_or(source.len(), |n| n + 1);
        let mut line = js::slice(&source, at, newline.unwrap_or(source.len()));
        if in_body {
            joined.extend_from_slice(js::slice(&source, at, next));
            if pending.first().is_some_and(|h| terminates(line, h)) {
                pending.remove(0);
            }
            in_body = !pending.is_empty();
            (at, logical) = (next, next);
            continue;
        }
        if powershell {
            line = line.strip_suffix(&[u(b'\r')]).unwrap_or(line);
        }
        let mark = (at + line.len()).saturating_sub(1);
        let end = if newline.is_some() && !line.is_empty() && !kept(mark) { ending(line, powershell) } else { End::Ends };
        match end {
            End::Continued => joined.extend_from_slice(&line[..line.len() - 1]),
            End::Ends | End::Unsure => {
                unread |= matches!(end, End::Unsure);
                joined.extend_from_slice(js::slice(&source, at, next));
                let declared = tokens.iter().filter(|t| t.kind == TokenKind::Heredoc && t.start >= logical);
                pending.extend(declared.filter(|t| t.start < next).filter_map(|t| heredoc_delimiter(&source, t.start)));
                in_body = !pending.is_empty();
                logical = next;
            }
        }
        at = next;
    }
    Joined { text: Cow::Owned(js::string(&joined)), unread }
}
