//! Joins the lines a shell reads as one. The lexer says where comments and heredocs stand: a line in either does not
//! continue into the next.

use std::borrow::Cow;

use crate::js::{self, u};
use crate::shell_lexer::{lex, LexOptions, TokenKind};
use crate::shell_lexer_spans::{heredoc_delimiter, terminates, Heredoc};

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

/// The text with its continued lines joined: a backslash (a backtick under PowerShell) before a newline. Heredoc bodies
/// stand as written.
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
            let holds = t.kind == TokenKind::Comment || (t.kind == TokenKind::Word && t.raw.contains("<<"));
            holds && t.start <= at && at < t.end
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
