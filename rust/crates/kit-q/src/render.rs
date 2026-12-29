//! The rows of a line search, shaped for a reader who keeps only the first lines (scripts/q-code-rank.mjs).

use std::collections::HashSet;
use std::ops::RangeInclusive;

use crate::flags::Flags;
use crate::matching::FileHits;
use crate::pattern::Pattern;
use crate::row::Row;
use crate::text::{clip, split_lines, trim_end};

/// `head` with no count keeps this many lines; a longer answer over several files opens with their names.
const HEAD_LINES: usize = 10;
const HEADER_FILES: usize = 20;

/// The lines `start..=end` with the lines around them that `-A`, `-B` or `-C` ask for.
pub fn around(start: usize, end: usize, lines: usize, flags: &Flags) -> RangeInclusive<usize> {
    let first = (start as i64 - flags.before).max(0);
    let last = (end as i64 + flags.after).min(lines as i64 - 1);
    if last < first { RangeInclusive::new(1, 0) } else { first as usize..=last as usize }
}

/// The folder every path is in, empty for the root.
fn common_dir(paths: &[&str]) -> String {
    let folders: Vec<Vec<&str>> = paths
        .iter()
        .map(|path| {
            let mut parts: Vec<&str> = path.split('/').collect();
            parts.pop();
            parts
        })
        .collect();
    let first = folders.first().cloned().unwrap_or_default();
    let shared = first.iter().enumerate().take_while(|(i, part)| folders.iter().all(|folder| folder.get(*i) == Some(*part))).count();
    first[..shared].join("/")
}

fn header(files: &[FileHits], rows: usize) -> Option<Row> {
    if files.len() < 2 || rows <= HEAD_LINES {
        return None;
    }
    let hits: usize = files.iter().map(|file| file.hits.len()).sum();
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    let dir = common_dir(&paths);
    let skip = if dir.is_empty() { 0 } else { dir.len() + 1 };
    let names: Vec<&str> = paths.iter().take(HEADER_FILES).map(|path| &path[skip..]).collect();
    let more = if files.len() > HEADER_FILES { format!(", +{} more", files.len() - HEADER_FILES) } else { String::new() };
    let under = if dir.is_empty() { dir } else { format!(" under {dir}/") };
    Some(Row::note(format!("{hits} hit(s) in {} file(s){under}: {}{more}", files.len(), names.join(", "))))
}

/// The hits with their lines, or with `only` just the matched parts.
pub fn render(files: &[FileHits], flags: &Flags, only: Option<&Pattern>) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut shown = 0;
    let total: usize = files.iter().map(|file| file.hits.len()).sum();
    for file in files {
        if flags.is_full(shown) {
            break;
        }
        let lines = split_lines(&file.text);
        let mut emitted = HashSet::new();
        for &hit in &file.hits {
            if flags.is_full(shown) {
                break;
            }
            shown += 1;
            if let Some(only) = only {
                let parts = only.spans(lines[hit]).unwrap_or_default();
                rows.extend(parts.into_iter().map(|(from, to)| Row::hit(format!("{}:{}", file.path, hit + 1), clip(&lines[hit][from..to]))));
                continue;
            }
            for line in around(hit, hit, lines.len(), flags) {
                if emitted.insert(line) {
                    let mark = if line == hit { ':' } else { '-' };
                    rows.push(Row::hit(format!("{}{mark}{}", file.path, line + 1), clip(trim_end(lines[line]))));
                }
            }
        }
    }
    if flags.has_limit() && total > shown {
        rows.push(Row::note(format!("+{} more hit(s) in {} file(s) — --limit 0 for all", total - shown, files.len())));
    }
    let opening = if only.is_none() { header(files, rows.len()) } else { None };
    opening.into_iter().chain(rows).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, text: &str, hits: &[usize]) -> FileHits {
        FileHits { path: path.into(), text: text.into(), hits: hits.into(), ..FileHits::default() }
    }

    #[test]
    fn lines_around_two_hits_are_shown_once() {
        let flags = Flags { before: 1, after: 1, ..Flags::new() };
        let rows = render(&[file("a", "1\n2\n3\n4\n", &[1, 2])], &flags, None);
        assert_eq!(rows.iter().map(Row::loc).collect::<Vec<_>>(), ["a-1", "a:2", "a-3", "a-4"]);
    }

    #[test]
    fn a_long_answer_over_several_files_opens_with_their_names() {
        let text = "x\n".repeat(8);
        let hits: Vec<usize> = (0..8).collect();
        let rows = render(&[file("s/a", &text, &hits), file("s/b/c", &text, &hits)], &Flags::new(), None);
        assert_eq!(rows[0], Row::note("16 hit(s) in 2 file(s) under s/: a, b/c"));
        let cut = render(&[file("s/a", &text, &hits)], &Flags { limit: 2.0, ..Flags::new() }, None);
        assert_eq!(cut.last(), Some(&Row::note("+6 more hit(s) in 1 file(s) — --limit 0 for all")));
    }
}
