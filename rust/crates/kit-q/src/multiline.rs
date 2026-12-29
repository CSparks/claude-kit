//! `q code --multiline`: a pattern over a whole file, whose matches carry line ranges (scripts/q-multiline.mjs).

use crate::flags::Flags;
use crate::matching::FileHits;
use crate::pattern::{Exhausted, Pattern};
use crate::row::Row;
use crate::text::{clip, split_lines, trim_end};

/// A match over more lines than this is dropped, so a greedy `.*` cannot swallow a file.
const MAX_LINES: usize = 50;
const NEWLINE_MARK: &str = " ⏎ ";

/// One match: its first and last line, counted from zero, and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

pub fn spans(body: &str, pattern: &Pattern) -> Result<Vec<Span>, Exhausted> {
    let starts: Vec<usize> = std::iter::once(0).chain(body.match_indices('\n').map(|(at, _)| at + 1)).collect();
    let line_of = |offset: usize| starts.partition_point(|start| *start <= offset) - 1;
    let found = pattern.spans(body)?.into_iter().map(|(from, to)| Span { start: line_of(from), end: line_of(to - 1), text: body[from..to].to_string() });
    Ok(found.filter(|span| span.end - span.start < MAX_LINES).collect())
}

/// The match on one row: each newline, with the indent after it, is a mark.
fn on_one_row(text: &str) -> String {
    let mut parts = text.split('\n').peekable();
    let mut out = String::new();
    let mut is_first = true;
    while let Some(part) = parts.next() {
        let part = if is_first { part } else { part.trim_start_matches(kit_base::jstext::is_space) };
        let is_last = parts.peek().is_none();
        // White space alone between two newlines belongs to the first of them.
        if !is_first && !is_last && part.is_empty() {
            continue;
        }
        out.push_str(if is_last { part } else { part.strip_suffix('\r').unwrap_or(part) });
        if !is_last {
            out.push_str(NEWLINE_MARK);
        }
        is_first = false;
    }
    out
}

/// `path:12-14` on the first line of a match, `path:13` on the rest of it, `path-11` on the lines around.
pub fn render(files: &[FileHits], flags: &Flags) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut shown = 0;
    let total: usize = files.iter().map(|file| file.spans.len()).sum();
    for file in files {
        let lines = split_lines(&file.text);
        let mut emitted = std::collections::HashSet::new();
        for span in &file.spans {
            if flags.is_full(shown) {
                break;
            }
            shown += 1;
            let range = if span.end > span.start { format!("{}-{}", span.start + 1, span.end + 1) } else { (span.start + 1).to_string() };
            if flags.only {
                rows.push(Row::hit(format!("{}:{range}", file.path), clip(&on_one_row(&span.text))));
                continue;
            }
            for line in crate::render::around(span.start, span.end, lines.len(), flags) {
                if !emitted.insert(line) {
                    continue;
                }
                let loc = match line {
                    line if line == span.start => format!("{}:{range}", file.path),
                    line if (span.start..=span.end).contains(&line) => format!("{}:{}", file.path, line + 1),
                    line => format!("{}-{}", file.path, line + 1),
                };
                rows.push(Row::hit(loc, clip(trim_end(lines[line]))));
            }
        }
    }
    if flags.has_limit() && total > shown {
        rows.push(Row::note(format!("+{} more match(es) in {} file(s) — --limit 0 for all", total - shown, files.len())));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js_pattern::Options;

    #[test]
    fn a_match_is_placed_by_its_lines() {
        let pattern = Pattern::new(r"b\n\s*c", Options { ignore_case: false, multiline: true }).unwrap();
        assert_eq!(spans("a\nb\n  c\nb\n", &pattern).unwrap(), [Span { start: 1, end: 2, text: "b\n  c".into() }]);
        assert_eq!(on_one_row("a\r\n   b\n\n  c"), "a ⏎ b ⏎ c");
    }
}
