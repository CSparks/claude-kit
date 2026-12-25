//! The command texts a segment's parentheses and braces hide: group bodies, block tails and the pieces between marks.

use std::collections::HashSet;

use crate::js::{self, u};
use crate::shell_lexer::{lex, LexOptions, TokenKind};

const PARTS_BUDGET: usize = 1_000_000;
const TAIL_END: &str = " \t\r\n)}";
const PART_OPEN: &str = " \t\r\n(";
const PART_CLOSE: &str = " \t\r\n)";
const WORD_GOES_ON: &str = "\\/.,:=+@%_-";

fn trim_end<'a>(text: &'a [u16], drop: &str) -> &'a [u16] {
    let keep = text.iter().rposition(|&c| !js::in_set(c, drop)).map_or(0, |i| i + 1);
    &text[..keep]
}

fn trim_start<'a>(text: &'a [u16], drop: &str) -> &'a [u16] {
    let from = text.iter().position(|&c| !js::in_set(c, drop)).unwrap_or(text.len());
    &text[from..]
}

fn flat(shell: &str) -> LexOptions<'_> {
    LexOptions { shell, flat: true, ..LexOptions::default() }
}

/// Bash runs nothing from `\$(...)`, so the `(` at `at` opens no command.
fn dead_group(text: &[u16], at: usize, shell: &str) -> bool {
    shell != "powershell" && js::starts_with(text, at.saturating_sub(2), "\\$")
}

fn bodies(text: &str, units: &[u16], shell: &str) -> Vec<Vec<u16>> {
    let mut opened = Vec::new();
    let mut found = Vec::new();
    let mut stray = false;
    for token in lex(text, flat(shell)).tokens {
        if token.kind == TokenKind::Open && token.op.ends_with('(') {
            opened.push(if dead_group(units, token.start, shell) { units.len() } else { token.end });
        } else if token.kind == TokenKind::Close && token.op == ")" {
            let from = opened.pop();
            if from.is_some() || !stray {
                found.push(js::slice(units, from.unwrap_or(0), token.start).to_vec());
            }
            stray |= from.is_none();
        }
    }
    found.extend(opened.into_iter().map(|from| js::slice(units, from, units.len()).to_vec()));
    found
}

/// The text inside every unquoted parenthesis pair of a segment, at any depth. A `)` whose opener stands in an earlier
/// segment closes the text before it (the first such `)`); a `(` closed in a later segment opens the text after it.
pub fn group_bodies(text: &str, shell: &str) -> Vec<String> {
    bodies(text, &js::units(text), shell).iter().map(|body| js::string(body)).collect()
}

/// The positions of the `{` and `}` of one word that stand outside its quotes and behind no escape.
fn bare_braces(word: &[u16], escape: u16) -> Vec<usize> {
    let mut found = Vec::new();
    let mut quote = 0u16;
    let mut i = 0;
    while i < word.len() {
        let c = word[i];
        if c == escape && quote != u(b'\'') {
            i += 1;
        } else if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if c == u(b'"') || c == u(b'\'') {
            quote = c;
        } else if c == u(b'{') || c == u(b'}') {
            found.push(i);
        }
        i += 1;
    }
    found
}

struct BlockMark {
    mark: u16,
    at: usize,
    after: usize,
}

/// Every unquoted `(`, `)`, `{` and `}` of a segment as the lexer reads it, and where a `}` standing apart ends a block.
fn block_marks(text: &str, units: &[u16], shell: &str) -> (Vec<BlockMark>, Vec<usize>) {
    let mut marks = Vec::new();
    let mut ends = Vec::new();
    let escape = if shell == "powershell" { u(b'`') } else { u(b'\\') };
    for token in lex(text, flat(shell)).tokens {
        let paren = (token.kind == TokenKind::Open && token.op.ends_with('('))
            || (token.kind == TokenKind::Close && token.op == ")");
        if paren {
            let mark = token.op.encode_utf16().last().unwrap_or_default();
            marks.push(BlockMark { mark, at: token.start, after: token.end });
        } else if token.kind == TokenKind::Word {
            for at in bare_braces(&js::units(&token.raw), escape).into_iter().map(|i| token.start + i) {
                let Some(&mark) = units.get(at) else { continue };
                marks.push(BlockMark { mark, at, after: at + 1 });
                if mark == u(b'}') && js::at(units, at as isize - 1).is_some_and(js::is_space_unit) {
                    ends.push(at);
                }
            }
        }
    }
    (marks, ends)
}

/// `${ROOT}/git` and `$(pwd)/git` go on with the same word past the closer: no command starts there.
fn glued_on(text: &[u16], found: &BlockMark) -> bool {
    (found.mark == u(b')') || found.mark == u(b'}'))
        && text.get(found.after).is_some_and(|&c| js::in_set(c, WORD_GOES_ON))
}

/// Past what closes or opens around a command: `.Count`, blanks, brackets, `then`, `do`, `else`.
fn past_prefix(text: &[u16], mut at: usize) -> usize {
    loop {
        let word = |i: usize| text.get(i).copied().is_some_and(js::is_word_unit);
        let spaced = |i: usize| text.get(i).copied().is_some_and(js::is_space_unit);
        if js::is(text, at, b'.') && word(at + 1) {
            at += 1;
            while word(at) {
                at += 1;
            }
        } else if spaced(at) || text.get(at).is_some_and(|&c| js::in_set(c, "){}")) {
            at += 1;
        } else if let Some(keyword) =
            ["then", "do", "else"].iter().find(|k| js::starts_with(text, at, k) && spaced(at + k.len()))
        {
            at += keyword.len();
        } else {
            return at;
        }
    }
}

/// The command after every `)`, `{` and `}` of a segment up to a closing brace that stands apart.
fn block_tails(text: &[u16], marks: &[BlockMark], ends: &[usize]) -> Vec<Vec<u16>> {
    let mut tails = Vec::new();
    let mut covered = 0;
    let mut next = 0;
    for found in marks {
        // A mark inside the prefix already skipped leads to the same tail.
        let skipped = found.mark == u(b'(')
            || found.after < covered
            || (found.mark == u(b'}') && glued_on(text, found));
        if skipped {
            continue;
        }
        covered = past_prefix(text, found.after);
        while next < ends.len() && ends[next] < covered {
            next += 1;
        }
        let end = ends.get(next).copied().unwrap_or(text.len());
        tails.push(trim_end(js::slice(text, covered, end), TAIL_END).to_vec());
    }
    tails
}

/// The text between each mark and the next: a command start that no closer or block end hides.
fn mark_pieces(text: &[u16], marks: &[BlockMark], shell: &str) -> Vec<Vec<u16>> {
    let mut next = 0;
    let mut pieces = Vec::new();
    for found in marks {
        if glued_on(text, found) || (found.mark == u(b'(') && dead_group(text, found.at, shell)) {
            continue;
        }
        let from = past_prefix(text, found.after);
        while next < marks.len() && marks[next].at < from {
            next += 1;
        }
        let end = marks.get(next).map_or(text.len(), |m| m.at);
        pieces.push(trim_end(js::slice(text, from, end), TAIL_END).to_vec());
    }
    pieces
}

pub(super) struct Parts {
    pub parts: Vec<String>,
    /// Together they outrun the reading budget: each is then only its start.
    pub cut: bool,
}

/// Group bodies, block tails and pieces between marks, the parentheses around each cut, none twice.
pub(super) fn inner_parts(text: &str, shell: &str) -> Parts {
    let units = js::units(text);
    let (marks, ends) = block_marks(text, &units, shell);
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    let all = bodies(text, &units, shell)
        .into_iter()
        .chain(block_tails(&units, &marks, &ends))
        .chain(mark_pieces(&units, &marks, shell));
    for part in all {
        let part = trim_end(trim_start(&part, PART_OPEN), PART_CLOSE).to_vec();
        if !part.is_empty() && seen.insert(part.clone()) {
            found.push(part);
        }
    }
    let cut = found.iter().map(Vec::len).sum::<usize>() > PARTS_BUDGET;
    let limit = if cut { PARTS_BUDGET.div_ceil(found.len().max(1)) } else { usize::MAX };
    Parts { parts: found.iter().map(|part| js::string(js::slice(part, 0, limit))).collect(), cut }
}
