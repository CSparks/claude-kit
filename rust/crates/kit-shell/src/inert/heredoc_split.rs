//! Cuts the heredoc bodies an interpreter reads out of a shell line. Every index is a UTF-16 unit index into the line.
//!
//! A heredoc body is cut from `bare` only when its command is node or python and the body is proven inert. `code_ats`
//! holds the segment index of each segment a heredoc, here-string, `<` redirect or pipe feeds when an interpreter word
//! stands in it. `exact`: every interpreter mention of the line stands in such a segment, a cut body or inert text.
//! `None` whenever a form is not read exactly.

mod mentions;
mod segment;

use super::inert_code_body::proven_inert;
use super::inert_spans::{inert_spans, is_interpreter, readable_marks};
use super::shell_capable_code::is_shell_capable;
use crate::js::{self, u};
use crate::shell_lexer::{lex, LexOptions, Token, TokenKind};
use crate::shell_lexer_spans::{heredoc_delimiter, terminates, Heredoc};

pub use mentions::interpreter_mentions;
use segment::{interpreter_at, is_boundary, output_targets, segment_words, unread_lead};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expanded {
    pub text: String,
    /// The segment index of the line that opened the body.
    pub at: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeredocBody {
    pub body: String,
    pub quoted: bool,
    /// The files its command writes.
    pub targets: Vec<String>,
    /// The lead word of its command.
    pub lead: String,
    /// Where its operator and delimiter word stand.
    pub operator: (usize, usize),
    /// Where its body and terminator line stand.
    pub span: (usize, usize),
    pub cut: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeredocSplit {
    pub bare: String,
    /// The cut bodies whose delimiter is unquoted: the shell runs their `$(...)`.
    pub expanded: Vec<Expanded>,
    pub heredocs: Vec<HeredocBody>,
    pub code_ats: Vec<usize>,
    pub exact: bool,
    /// A pipe feeds a segment that runs an interpreter.
    pub piped_code: bool,
}

struct Pending {
    delimiter: Heredoc,
    lead: String,
    operator: (usize, usize),
    kind: &'static str,
    at: usize,
    targets: Vec<String>,
}

/// The body lines from `from` up to the terminator line: the body's end and the index past the terminator line.
fn body_from(text: &[u16], from: usize, heredoc: &Heredoc) -> Option<(usize, usize)> {
    let mut at = from;
    while at < text.len() {
        let line_end = js::find(text, b'\n', at);
        let next = line_end.map_or(text.len(), |end| end + 1);
        if terminates(js::slice(text, at, line_end.unwrap_or(text.len())), heredoc) {
            return Some((at, next));
        }
        at = next;
    }
    None
}

/// The line names an interpreter by a raw mention or a lexer word, or leads a segment with a variable or substitution:
/// a line the splitter cannot read still may feed code.
pub fn names_interpreter(cmd: &str, shell: &str) -> bool {
    if !interpreter_mentions(cmd).is_empty() {
        return true;
    }
    let tokens = lex(cmd, LexOptions::shell(shell)).tokens;
    let mut leading = true;
    for (i, token) in tokens.iter().enumerate() {
        if token.kind == TokenKind::Open && ["`", "$(", "<(", ">("].contains(&token.op) {
            if leading {
                return true;
            }
            continue;
        }
        if is_boundary(token) || token.kind == TokenKind::Open {
            leading = true;
            continue;
        }
        if token.kind != TokenKind::Word || token.redirect {
            continue;
        }
        if interpreter_at(&tokens, i) {
            return true;
        }
        let lead = leading && !segment::is_assignment(&token.raw);
        if lead {
            leading = false;
        }
        if lead && unread_lead(&token.raw) {
            return true;
        }
    }
    false
}

#[derive(Default)]
struct Feeds {
    fed_ats: Vec<usize>,
    recorded: Vec<(usize, usize)>,
    unplaced: bool,
}

impl Feeds {
    /// The segment's lead word, and whether it runs an interpreter or has a lead that cannot be read.
    fn take(&mut self, tokens: &[Token], index: usize, at: usize) -> (String, bool) {
        let words = segment_words(tokens, index);
        let runs = !words.interpreters.is_empty() || words.unread;
        if runs && !self.fed_ats.contains(&at) {
            self.fed_ats.push(at);
        }
        self.recorded.extend(words.interpreters.iter().map(|&i| (tokens[i].start, tokens[i].end)));
        self.unplaced = self.unplaced || words.unread;
        (words.lead, runs)
    }
}

fn read_only_lead(lead: &str) -> bool {
    const LEADS: &[&str] = &[
        "grep", "egrep", "fgrep", "rg", "ag", "ack", "pgrep", "pkill", "which", "whereis", "type", "man", "echo",
        "printf",
    ];
    LEADS.iter().any(|l| lead.eq_ignore_ascii_case(l))
}

pub fn split_heredocs(cmd: &str, shell: &str) -> Option<HeredocSplit> {
    if cmd.contains("$[") {
        return None;
    }
    let lexed = lex(cmd, LexOptions::shell(shell));
    if !readable_marks(cmd, &lexed.marks) {
        return None;
    }
    let tokens = lexed.tokens;
    let text = js::units(cmd);
    let ops_before: Vec<usize> = tokens
        .iter()
        .scan(0, |ops, token| {
            let before = *ops;
            *ops += usize::from(token.kind == TokenKind::Op);
            Some(before)
        })
        .collect();
    let mut pending: Vec<Pending> = Vec::new();
    let mut cuts: Vec<(usize, usize)> = Vec::new();
    let mut out = HeredocSplit::default();
    let mut feeds = Feeds::default();
    let mut piped_code = false;
    let mut resume = 0;
    for (index, token) in tokens.iter().enumerate() {
        if token.start < resume {
            continue;
        }
        if token.kind == TokenKind::Op && token.op == "|" && index + 1 < tokens.len() {
            let (lead, runs) = feeds.take(&tokens, index + 1, ops_before[index] + 1);
            if runs && !read_only_lead(&lead) {
                piped_code = true;
            }
        } else if token.kind == TokenKind::Heredoc || (token.kind == TokenKind::Redirect && token.op.contains('<')) {
            let (lead, _) = feeds.take(&tokens, index, ops_before[index]);
            if token.kind == TokenKind::Heredoc && (token.op == "<<" || token.op == "<<-") {
                let from = token.end.checked_sub(token.op.len())?;
                let delimiter = heredoc_delimiter(&text, from)?;
                let word = tokens.get(index + 1)?;
                if delimiter.escaped
                    || word.kind != TokenKind::Word
                    || !word.redirect
                    || word.end != delimiter.end
                    || js::units(&word.value) != delimiter.word
                {
                    return None;
                }
                let kind = if !is_interpreter(&lead) {
                    ""
                } else if lead.get(..4).is_some_and(|h| h.eq_ignore_ascii_case("node")) {
                    "node"
                } else {
                    "python"
                };
                pending.push(Pending {
                    operator: (from, delimiter.end),
                    delimiter,
                    lead,
                    kind,
                    at: ops_before[index],
                    targets: output_targets(&tokens, index),
                });
            }
        } else if !pending.is_empty() && token.kind == TokenKind::Op && text.get(token.start) == Some(&u(b'\n')) {
            let mut from = token.end;
            for heredoc in pending.drain(..) {
                let (end, next) = body_from(&text, from, &heredoc.delimiter)?;
                let body = js::string(js::slice(&text, from, end));
                let cut = !heredoc.kind.is_empty() && !is_shell_capable(&body) && proven_inert(&body, heredoc.kind);
                if cut {
                    cuts.push((from, next));
                    if !heredoc.delimiter.quoted {
                        out.expanded.push(Expanded { text: body.clone(), at: heredoc.at });
                    }
                }
                out.heredocs.push(HeredocBody {
                    body,
                    quoted: heredoc.delimiter.quoted,
                    targets: heredoc.targets,
                    lead: heredoc.lead,
                    operator: heredoc.operator,
                    span: (from, next),
                    cut,
                });
                from = next;
            }
            resume = from;
        }
    }
    if !pending.is_empty() {
        return None;
    }
    let mut bare = Vec::with_capacity(text.len());
    let mut from = 0;
    for &(start, end) in &cuts {
        bare.extend_from_slice(js::slice(&text, from, start));
        from = end;
    }
    bare.extend_from_slice(js::slice(&text, from, text.len()));
    let inert = inert_spans(cmd, shell);
    let within = |ranges: &[(usize, usize)], at: usize| ranges.iter().any(|&(from, to)| at >= from && at < to);
    let placed = |at: usize| within(&cuts, at) || within(&inert, at) || within(&feeds.recorded, at);
    let loose = tokens.iter().enumerate().any(|(i, t)| interpreter_at(&tokens, i) && !placed(t.start))
        || interpreter_mentions(cmd).iter().any(|&(at, _)| !placed(at));
    out.bare = js::string(&bare);
    out.exact = !feeds.unplaced && !loose;
    out.piped_code = piped_code || !out.exact;
    out.code_ats = feeds.fed_ats;
    Some(out)
}
