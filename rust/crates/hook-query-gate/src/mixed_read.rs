//! Whether the reads of named files a call was refused for may run beside its other commands (KIT-D239, KIT-T2736):
//! each stands in a pipeline proven to only read, and no command of the call that does more names a file it reads.

use kit_shell::shell_segments::Segment;
use tree_changes::only_reads;

/// The segments of the pipeline the one at `at` stands in, as first and last places.
fn pipeline(parts: &[Segment], at: usize) -> (usize, usize) {
    let piped = |i: usize| parts.get(i).is_some_and(|part| part.after == "|");
    let first = (0..=at).rev().find(|i| !piped(*i)).unwrap_or(0);
    let last = (at..parts.len()).find(|i| !piped(i + 1)).unwrap_or(at);
    (first, last)
}

fn line_of(parts: &[Segment], (first, last): (usize, usize)) -> String {
    parts[first..=last].iter().map(|part| part.text.trim()).collect::<Vec<_>>().join(" | ")
}

/// The words of a pipeline that can name a file.
fn paths(line: &str) -> impl Iterator<Item = &str> {
    let words = line.split_whitespace().map(|word| word.trim_matches(['"', '\'']));
    words.filter(|word| word.contains(['/', '\\', '.']) && *word != "/dev/null" && !word.starts_with(['-', '2']))
}

/// `at` holds the places of the refused reads among `parts`.
pub fn reads_run_beside(parts: &[Segment], at: &[usize], kit_root: &str, home: &str) -> bool {
    let reads = |line: &str| only_reads(line, kit_root, home);
    let others: Vec<String> = (0..parts.len()).map(|i| line_of(parts, pipeline(parts, i))).filter(|line| !reads(line)).collect();
    !at.is_empty()
        && at.iter().all(|at| {
            let line = line_of(parts, pipeline(parts, *at));
            reads(&line) && !paths(&line).any(|path| others.iter().any(|other| other.contains(path)))
        })
}
