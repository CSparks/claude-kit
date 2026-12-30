//! `move-lines [--append] [--dry-run] <source> <ranges>=<dest> [<ranges>=<dest> ...]`: moves lines of a source file into
//! other files as they are, reads every file back and proves that no line was lost or changed, or puts all of them back.
//! The moved lines get no header: imports are added with Edit, which has the new file checked.

mod guard;
mod plan;

use std::io;

use kit_base::{jspath, local_files};
use kit_shell::shell_segments::to_path;
use kit_store::command::{file_error, Answer, Call, FAILED};
use kit_store::dispatch::limits::file_length_verdict;

use crate::{on_disk, refused, said};
use guard::Guard;
use plan::{difference, join, moves, ranges, split, Line, Spec};

const USAGE: &str = "usage: move-lines [--append] [--dry-run] <source> <ranges>=<dest> [<ranges>=<dest> ...]";
const APPEND: &str = "--append";
const DRY_RUN: &str = "--dry-run";
/// Lines of a failed proof that are told.
const DIFFERENCES_SHOWN: usize = 10;

struct Typed {
    source: String,
    specs: Vec<Spec>,
    is_append: bool,
    is_dry_run: bool,
}

fn typed(call: &Call) -> Result<Typed, String> {
    let has = |flag: &str| call.args.iter().any(|arg| arg == flag);
    let full = |path: &str| call.resolve(&to_path(path, &call.env));
    let mut words = call.args.iter().filter(|arg| *arg != APPEND && *arg != DRY_RUN);
    let source = words.next().filter(|source| !source.is_empty()).ok_or(USAGE)?;
    let spec = |text: &String| match text.split_once('=') {
        Some((lines, dest)) if !lines.is_empty() && !dest.is_empty() => Ok(Spec { ranges: ranges(lines)?, dest: full(dest) }),
        _ => Err(format!("bad spec '{text}': use <ranges>=<dest>, e.g. 10-120=src/part.cpp")),
    };
    let specs: Vec<Spec> = words.map(spec).collect::<Result<_, _>>()?;
    if specs.is_empty() {
        return Err(USAGE.to_string());
    }
    Ok(Typed { source: full(source), specs, is_append: has(APPEND), is_dry_run: has(DRY_RUN) })
}

/// One file the move writes.
struct Written<'a> {
    path: &'a str,
    /// Its text before the move; `None` for a new file.
    before: Option<Vec<u8>>,
    after: Vec<u8>,
}

impl Written<'_> {
    fn lines_before(&self) -> usize {
        self.before.as_deref().map_or(0, |text| split(text).lines.len())
    }

    fn lines_after(&self) -> usize {
        split(&self.after).lines.len()
    }

    fn put_back(&self) -> io::Result<()> {
        match &self.before {
            Some(text) => on_disk::write(self.path, text),
            None => on_disk::remove(self.path),
        }
    }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    local_files::read(path).map_err(|why| file_error(&why, "open", path))
}

fn destination<'a>(path: &'a str, lines: &[Line], end: &[u8], is_append: bool) -> Result<Written<'a>, String> {
    if !local_files::exists(path) {
        return Ok(Written { path, before: None, after: join(lines, end, true) });
    }
    if !is_append {
        return Err(format!("{path} exists: pass {APPEND} to add the lines at its end"));
    }
    let before = read(path)?;
    let old = split(&before);
    let after = join(&[&old.lines[..], lines].concat(), old.end, true);
    Ok(Written { path, before: Some(before), after })
}

fn check_lengths(files: &[Written]) -> Result<(), String> {
    let is_over = |file: &&Written| file_length_verdict(file.lines_before() as i64, file.lines_after() as i64) == "block";
    let over: Vec<String> = files.iter().filter(is_over).map(|file| format!("{} would be {} lines, over the hard limit: split it finer", file.path, file.lines_after())).collect();
    if over.is_empty() { Ok(()) } else { Err(over.join("\n  ")) }
}

/// Refuses when a file is no longer what the move was worked out from: another writer saved it meanwhile.
fn check_unchanged(files: &[Written]) -> Result<(), String> {
    let is_same = |file: &&Written| match &file.before {
        Some(before) => read(file.path).is_ok_and(|now| now == *before),
        None => !on_disk::holds_a_file(file.path),
    };
    match files.iter().find(|file| !is_same(file)) {
        Some(file) => Err(format!("{} was saved by another writer meanwhile: run it again", file.path)),
        None => Ok(()),
    }
}

/// Reads every file back: each holds what was meant for it, and the lines of the source are all there.
fn prove(before: &[Line], source: &Written, dests: &[Written], moved: &[Line]) -> Result<(), String> {
    let left = read(source.path)?;
    let differs = difference(before, &[&split(&left).lines[..], moved].concat());
    if !differs.is_empty() {
        let shown = differs.iter().take(DIFFERENCES_SHOWN).map(String::as_str).collect::<Vec<_>>().join(" | ");
        return Err(format!("sorted line diff is not empty ({} lines): {shown}", differs.len()));
    }
    for dest in dests {
        if read(dest.path)? != dest.after {
            return Err(format!("{}: it does not hold the lines written to it", dest.path));
        }
    }
    Ok(())
}

fn run_typed(call: &Call, typed: &Typed) -> Result<String, String> {
    let refuse = |why: String| format!("refused, nothing written: {why}");
    let Typed { source, specs, .. } = typed;
    let guard = Guard::new(&call.cwd, &call.kit_root, &call.env).map_err(refuse)?;
    guard.judge(source, specs.iter().map(|spec| spec.dest.as_str())).map_err(refuse)?;
    let text = read(source).map_err(refuse)?;
    let old = split(&text);
    let real = jspath::realpath(source);
    if specs.iter().any(|spec| jspath::realpath(&spec.dest) == real) {
        return Err(refuse("a destination is the source itself".to_string()));
    }
    let moves = moves(&old.lines, specs).map_err(refuse)?;
    let left = Written { path: source, before: Some(text.clone()), after: join(&moves.kept, old.end, old.ends_with_break) };
    let dests: Vec<Written> = moves.moved.iter().map(|(dest, lines)| destination(dest, lines, old.end, typed.is_append)).collect::<Result<_, _>>().map_err(refuse)?;
    let mut files = dests;
    files.push(left);
    check_lengths(&files).map_err(refuse)?;
    let (left, dests) = files.split_last().expect("the source stands last");

    let moved: Vec<Line> = moves.moved.iter().flat_map(|(_, lines)| lines.iter().copied()).collect();
    let mut summary = vec![format!("{source}: {} -> {} lines", old.lines.len(), moves.kept.len())];
    summary.extend(dests.iter().map(|dest| format!("{}: {} -> {} lines ({})", dest.path, dest.lines_before(), dest.lines_after(), if dest.before.is_some() { "appended" } else { "created" })));
    let summary = summary.join("\n  ");
    if typed.is_dry_run {
        return Ok(format!("move-lines (dry run, nothing written)\n  {summary}\n"));
    }

    // Hand-written text stays one: a file that holds some after the move is not recorded as a tool's own save.
    let is_clean = |file: &Written| file.before.as_deref().is_none_or(|before| guard.is_accounted_for(file.path, before));
    let is_source_clean = is_clean(left);
    let (credited, by_hand): (Vec<&Written>, Vec<&Written>) = files.iter().partition(|file| is_source_clean && is_clean(file));

    check_unchanged(&files).map_err(refuse)?;
    let written = files.iter().try_for_each(|file| on_disk::write(file.path, &file.after)).map_err(|why| why.to_string());
    if let Err(why) = written.and_then(|()| prove(&old.lines, left, dests, &moved)) {
        let stuck: Vec<String> = files.iter().filter_map(|file| Some(format!("{} ({})", file.path, file.put_back().err()?))).collect();
        let end = if stuck.is_empty() { "every file put back".to_string() } else { format!("NOT put back: {}", stuck.join(", ")) };
        return Err(format!("{why}; {end}"));
    }
    guard.credit(credited.iter().map(|file| file.path), call.now_ms);
    let told = |file: &&Written| format!("  {} is not recorded as a tool's own save: it holds lines that neither HEAD nor an Edit or Write accounts for\n", file.path);
    let by_hand: String = by_hand.iter().map(told).collect();
    let emptied = if moves.kept.is_empty() { format!("  {source} is now empty and left in place: remove it through the normal, guarded route (q gates source)\n") } else { String::new() };
    Ok(format!(
        "move-lines: moved {} lines verbatim\n  {summary}\n  proof: sorted line diff of the source before against the source after plus the moved lines is empty ({} lines)\n{by_hand}{emptied}",
        moved.len(),
        old.lines.len()
    ))
}

pub fn run(call: &Call) -> Option<Answer> {
    let done = typed(call).and_then(|typed| run_typed(call, &typed));
    Some(done.map_or_else(|why| refused(FAILED, format!("move-lines: {why}\n")), said))
}

#[cfg(test)]
mod tests {
    use hook_core::testing::TempDir;

    use super::*;

    #[test]
    fn a_file_saved_since_it_was_read_stops_the_move() {
        let dir = TempDir::new("move-unchanged");
        dir.write("source.rs", "a\n");
        let (source, new) = (dir.path("source.rs"), dir.path("new.rs"));
        let files = [
            Written { path: &new, before: None, after: b"a\n".to_vec() },
            Written { path: &source, before: Some(b"a\n".to_vec()), after: Vec::new() },
        ];
        assert_eq!(check_unchanged(&files), Ok(()));
        dir.write("new.rs", "another writer's\n");
        assert!(check_unchanged(&files).is_err_and(|why| why.contains("new.rs was saved")));
        assert!(check_unchanged(&files[1..]).is_ok());
        dir.write("source.rs", "another writer's\n");
        assert!(check_unchanged(&files[1..]).is_err_and(|why| why.contains("source.rs was saved")));
    }
}
