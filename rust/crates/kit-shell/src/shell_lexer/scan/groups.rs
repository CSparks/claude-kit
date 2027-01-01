//! The steps of groups, substitutions, redirections, and the constructs a line is marked for.

use super::{Inert, Opened, State};
use crate::js::{self, u};
use crate::shell_lexer::{reason, Mark, Token, TokenKind};
use crate::shell_lexer_rules::is_plain_hash_lead;
use crate::shell_lexer_spans::heredoc_delimiter;

const CASE_WORD: &str = "case";
const COMMAND_WORDS: [&str; 7] = ["then", "do", "else", "elif", "time", "!", "{"];

/// Longest first, as the alternation is tried.
const REDIRECTS: [&str; 12] = ["&>>", "&>", "<<<", "<<-", "<<", ">>", ">|", ">&", "<&", "<>", "<", ">"];

/// True when the text ends where a command starts: at its start, after an operator or `(`, `)`, newline, or after a
/// word that leads a command, blanks allowed behind either.
fn command_starts_after(head: &[u16]) -> bool {
    let Some(last) = head.iter().rposition(|&c| !js::is_space_unit(c)) else { return true };
    let (trimmed, blanks) = head.split_at(last + 1);
    if blanks.contains(&u(b'\n')) || js::in_set(trimmed[last], ";&|()") {
        return true;
    }
    COMMAND_WORDS.iter().any(|word| {
        let from = trimmed.len().checked_sub(word.len()).filter(|&from| js::starts_with(trimmed, from, word));
        from.is_some_and(|from| trimmed[..from].last().is_none_or(|&c| js::is_space_unit(c)))
    })
}

/// True when the character at `at` follows an odd run of the escape character: it is part of a word.
fn escaped_at(src: &[u16], at: isize, escape: Option<u8>) -> bool {
    let Some(escape) = escape else { return false };
    let mut run = 0;
    while js::at(src, at - run - 1) == Some(u(escape)) {
        run += 1;
    }
    run % 2 == 1
}

impl State<'_> {
    /// Marks a case statement, and a comment or heredoc inside a group; a heredoc's delimiter (none inside `$((` or
    /// `((`) waits for its body, a hash that starts a word starts an inert comment.
    pub(super) fn mark_unbounded(&mut self, i: usize) {
        let (src, rules) = (self.src, self.rules);
        let prev = js::at(src, i as isize - 1);
        let case_lead = prev.is_none_or(|p| js::is_space_unit(p) || js::in_set(p, ";&|("));
        let after = src.get(i + CASE_WORD.len()).copied();
        if js::starts_with(src, i, CASE_WORD) && case_lead && after.is_none_or(js::is_space_unit) {
            let command = Some(command_starts_after(js::slice(src, 0, i)));
            self.marks.push(Mark { reason: reason::CASE_STATEMENT, at: i, command });
        }
        let hash = src[i] == u(b'#') && !prev.is_some_and(is_plain_hash_lead);
        let heredoc = js::starts_with(src, i, "<<");
        if (hash || heredoc) && self.depth() > 0 {
            self.mark(reason::GROUP_COMMENT, i);
        }
        let arithmetic = self.stack.last().is_some_and(|opened| opened.arithmetic);
        if heredoc && !js::starts_with(src, i, "<<<") && prev != Some(u(b'<')) && !arithmetic {
            self.pending.extend(heredoc_delimiter(src, i));
        }
        let block = rules.block_comments && prev == Some(u(b'<'));
        // Only PowerShell ends a word at a blank outside ASCII.
        let powershell = rules.doubled;
        let blank = |p: u16| js::in_set(p, " \t\n") || (powershell && js::is_space_unit(p));
        let new_word = prev.is_none_or(|p| blank(p) || js::in_set(p, ";&|()"))
            || (rules.backtick && prev == Some(u(b'`')));
        let word_start = (new_word && self.glued_at != Some(i)) || block;
        if src[i] != u(b'#') || !word_start || escaped_at(src, i as isize - 1, rules.escape) {
            return;
        }
        self.inert = if block { Inert::Block } else { Inert::Line };
        let end = if block {
            (i..src.len()).find(|&j| js::starts_with(src, j, "#>"))
        } else {
            js::find(src, b'\n', i)
        };
        self.tokens.push(Token {
            kind: TokenKind::Comment, op: "", raw: String::new(), value: String::new(), literal: String::new(),
            redirect: false, start: i, end: end.unwrap_or(src.len()), depth: None,
        });
    }

    pub(super) fn open(&mut self, i: usize, op: &'static str) -> usize {
        let sub = op != "(";
        if (sub && !self.spans) || (!sub && !self.in_span()) {
            self.end_word(i);
        }
        let end = i + op.len();
        self.emit(TokenKind::Open, op, i, end);
        let (arithmetic, substituted) = self.stack.last().map_or((false, false), |around| (around.arithmetic, around.substituted));
        self.stack.push(Opened { op, at: i, arithmetic: arithmetic || js::is(self.src, end, b'('), substituted: substituted || sub });
        if self.in_span() {
            self.keep(i, end);
        }
        end
    }

    pub(super) fn close(&mut self, i: usize) -> usize {
        let spanned = self.in_span();
        if self.stack.pop().is_some_and(|opened| opened.op != "(") {
            self.glued_at = Some(i + 1);
        }
        if spanned {
            self.add(i, i + 1, &[u(b')')]);
        } else {
            self.end_word(i);
        }
        self.emit(TokenKind::Close, ")", i, i + 1);
        i + 1
    }

    pub(super) fn backtick_span(&mut self, i: usize) -> usize {
        let opening = self.backtick.is_none();
        let spanned = self.in_span();
        if !opening && spanned {
            self.add(i, i + 1, &[u(b'`')]);
        }
        self.backtick = opening.then_some(i);
        if !opening {
            self.glued_at = Some(i + 1);
        }
        if opening && self.spans {
            self.add(i, i + 1, &[u(b'`')]);
        } else if !spanned || !self.spans {
            self.end_word(i);
        }
        let kind = if opening { TokenKind::Open } else { TokenKind::Close };
        self.emit(kind, "`", i, i + 1);
        i + 1
    }

    pub(super) fn redirect(&mut self, i: usize) -> usize {
        let src = self.src;
        let op = REDIRECTS.iter().copied().find(|op| js::starts_with(src, i, op)).unwrap_or(">");
        let mut start = i;
        let fd = self.word.as_ref().map(|word| word.start).filter(|&from| {
            let number = js::slice(src, from, i);
            !number.is_empty() && number.iter().all(|&c| (u(b'0')..=u(b'9')).contains(&c))
        });
        match fd {
            Some(from) if !op.starts_with('&') => {
                start = from;
                self.word = None;
            }
            _ => self.end_word(i),
        }
        let kind = if op == "<<" || op == "<<-" { TokenKind::Heredoc } else { TokenKind::Redirect };
        let end = i + op.len();
        self.tokens.push(Token {
            kind, op, raw: String::new(), value: String::new(), literal: String::new(), redirect: false, start, end,
            depth: None,
        });
        self.target = true;
        end
    }
}
