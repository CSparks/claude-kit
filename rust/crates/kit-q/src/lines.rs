//! `q lines <file…> [--rev <rev>] [--range A-B | A- | N | -N] [--count] [--limit N]`: the lines of a file, or how many it
//! has, on disk or as committed (scripts/q-lines.mjs).

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::local_path::LocalPath;
use kit_store::js::number;
use regex::Regex;

use crate::closed::Room;
use crate::code_root::code_root;
use crate::ctx::{dirname, relative, Ctx};
use crate::index::source::is_text;
use crate::rev_git::{read_blobs, repo_top, resolve_rev};
use crate::row::Row;
use crate::text::{first_units, split_lines};

const DEFAULT_LINES: f64 = 200.0;
const MAX_FILE_BYTES: u64 = 200_000_000;
const BYTES_PER_MB: u64 = 1_000_000;
const MAX_LINE_UNITS: usize = 2000;
const USAGE: &str = "usage: q lines <file…> [--rev <rev>] [--range A-B | A- | N | -N] [--count] [--limit N]";

struct Asked {
    files: Vec<String>,
    rev: Option<String>,
    range: Option<String>,
    limit: f64,
    count: bool,
    clean_room: bool,
}

fn parse(args: &[String]) -> Result<Asked, String> {
    let mut asked = Asked { files: Vec::new(), rev: None, range: None, limit: DEFAULT_LINES, count: false, clean_room: false };
    let mut fault = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--rev" | "--range" | "--limit" => match args.next() {
                None => fault = Some(format!("q lines: {arg} needs a value")),
                Some(value) if arg == "--rev" => asked.rev = Some(value.clone()),
                Some(value) if arg == "--range" => asked.range = Some(value.clone()),
                Some(value) => asked.limit = number(value),
            },
            "--count" | "-c" => asked.count = true,
            "--clean-room" => asked.clean_room = true,
            _ if arg.starts_with("--") => fault = Some(format!("q lines does not take {arg}")),
            _ => asked.files.push(arg.clone()),
        }
    }
    fault.map_or(Ok(asked), Err)
}

static RANGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:([0-9]+)(?:(-)([0-9]*))?|-([0-9]+))$").expect("a pattern of this crate compiles"));

/// The first and last line a range names in a file of `total` lines.
fn span(range: &str, total: i64) -> Option<(i64, i64)> {
    let found = RANGE.captures(range)?;
    let at = |group: usize| found.get(group).map(|digits| digits.as_str().parse::<i64>().unwrap_or(i64::MAX / 2));
    if let Some(last) = at(4) {
        return Some(((total - last + 1).max(1), total));
    }
    let from = at(1)?;
    let to = match (found.get(2), found.get(3)) {
        (None, _) => from,
        (_, Some(digits)) if !digits.is_empty() => at(3)?,
        _ => total,
    };
    Some((from, to))
}

/// The path with its existing part in the spelling git reports.
fn real_path(path: &LocalPath) -> LocalPath {
    let mut at = path.clone();
    while let Some(folder) = Some(&at).filter(|at| !at.exists()).and_then(|at| at.parent()) {
        at = folder;
    }
    let tail = path.as_str().get(at.as_str().len()..).unwrap_or_default().trim_start_matches(['/', '\\']);
    let real = at.real().unwrap_or(at);
    if tail.is_empty() { real } else { real.join(tail).unwrap_or(real) }
}

/// Why a file has no text.
pub(crate) enum Lacking {
    Missing,
    Fault(String),
}

struct Reader<'a> {
    ctx: &'a Rc<Ctx>,
    asked: &'a Asked,
    /// The commit the revision names, by the top of its work tree.
    commits: HashMap<String, Option<String>>,
}

impl Reader<'_> {
    fn committed(&mut self, path: &LocalPath, rev: &str) -> Result<Vec<u8>, Lacking> {
        let env = &self.ctx.env;
        let path = real_path(path);
        let top = repo_top(&dirname(path.as_str()), env).ok_or_else(|| Lacking::Fault(format!("{path}: not inside a git repository")))?;
        let commit = self.commits.entry(top.clone()).or_insert_with(|| resolve_rev(&top, rev, env));
        let commit = commit.as_ref().ok_or_else(|| Lacking::Fault(format!("q lines --rev: unknown revision '{rev}' of {top}")))?;
        let rel = relative(&jspath::normalize(Style::native(), &top), path.as_str());
        read_blobs(&top, commit, std::slice::from_ref(&rel), env).remove(&rel).ok_or(Lacking::Missing)
    }

    fn rows(&mut self, file: &str) -> Vec<Row> {
        let local = match self.ctx.local(".", file) {
            Ok(local) => local,
            Err(why) => return vec![Row::note(format!("q lines: {why}"))],
        };
        if self.asked.clean_room {
            if let Some(refusal) = refused_by_room(self.ctx, &local) {
                return vec![refusal];
            }
        }
        let rev = self.asked.rev.as_deref().filter(|rev| !rev.is_empty());
        let read = match rev {
            Some(rev) => self.committed(&local, rev),
            None => from_disk(&local),
        };
        match read {
            Ok(bytes) => shown(&rev.map_or_else(|| file.to_string(), |rev| format!("{file}@{rev}")), &bytes, self.asked),
            Err(Lacking::Fault(text)) => vec![Row::note(text)],
            Err(Lacking::Missing) => vec![Row::note(format!("{file}: {}", rev.map_or_else(|| "not found".to_string(), |rev| format!("not in {rev}"))))],
        }
    }
}

/// The refusal of a file closed to a clean-room agent, by the caller's project or the file's own.
pub(crate) fn refused_by_room(ctx: &Rc<Ctx>, local: &LocalPath) -> Option<Row> {
    let roots = [code_root(ctx, &ctx.cwd, None), code_root(ctx, &dirname(local.as_str()), None)];
    Room::open(ctx, &roots.each_ref().map(String::as_str)).map_or_else(Some, |room| room.refuse(&[local.to_string()]))
}

pub(crate) fn from_disk(path: &LocalPath) -> Result<Vec<u8>, Lacking> {
    let meta = path.metadata().ok().filter(std::fs::Metadata::is_file).ok_or(Lacking::Missing)?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(Lacking::Fault(format!("{path}: over {} MB; read it with the Read tool by offset", MAX_FILE_BYTES / BYTES_PER_MB)));
    }
    path.read().map_err(|error| Lacking::Fault(format!("{path}: {error}")))
}

fn shown(name: &str, bytes: &[u8], asked: &Asked) -> Vec<Row> {
    if !is_text(bytes) {
        return vec![Row::note(format!("{name}: binary file"))];
    }
    let text = String::from_utf8_lossy(bytes);
    let lines = split_lines(&text);
    let total = lines.len() as i64;
    if asked.count {
        return vec![Row::hit(name, total.to_string())];
    }
    if total == 0 {
        return vec![Row::note(format!("{name}: empty file"))];
    }
    let wanted = asked.range.as_ref().map_or(Some((1, total)), |range| span(range, total));
    let Some((from, to)) = wanted else {
        return vec![Row::note(format!("q lines: --range '{}' is not A-B, A-, N or -N", asked.range.as_deref().unwrap_or_default()))];
    };
    let from = from.max(1);
    if from > total {
        return vec![Row::note(format!("{name}: {total} lines, none from {from}"))];
    }
    let end = to.min(total);
    let last = if asked.limit > 0.0 { end.min((from as f64 + asked.limit - 1.0) as i64) } else { end };
    let mut rows = vec![Row::note(format!("{name}: lines {from}-{last} of {total}"))];
    for n in from..=last {
        let line = lines[n as usize - 1];
        rows.push(Row::hit(n.to_string(), first_units(line.strip_suffix('\r').unwrap_or(line), MAX_LINE_UNITS)));
    }
    if end > last {
        rows.push(Row::note(format!("… {} more lines (--range {}-, or --limit 0 for all)", end - last, last + 1)));
    }
    rows
}

pub fn rows(ctx: &Rc<Ctx>, args: &[String]) -> Vec<Row> {
    match parse(args) {
        Err(fault) => vec![Row::note(fault)],
        Ok(asked) if asked.files.is_empty() => vec![Row::note(USAGE)],
        Ok(asked) => {
            let mut reader = Reader { ctx, asked: &asked, commits: HashMap::new() };
            asked.files.iter().flat_map(|file| reader.rows(file)).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_names_its_first_and_last_line() {
        let all = ["2-4", "8-", "3", "-2", "-99", "0-1"].map(|range| span(range, 10));
        assert_eq!(all, [Some((2, 4)), Some((8, 10)), Some((3, 3)), Some((9, 10)), Some((1, 10)), Some((0, 1))]);
        assert!(["", "a", "1-b", "1--2", "+1"].iter().all(|range| span(range, 10).is_none()));
    }

    #[test]
    fn a_long_answer_says_how_to_go_on() {
        let asked = parse(&["f".to_string(), "--limit".to_string(), "2".to_string()]).ok().unwrap();
        let texts: Vec<String> = shown("f", b"a\r\nb\nc\n", &asked).iter().map(|row| crate::row::printed(std::slice::from_ref(row), false)).collect();
        assert_eq!(texts[1..3], ["1  a\n", "2  b\n"]);
        assert!(texts[0].ends_with("  f: lines 1-2 of 3\n") && texts[3].contains("… 1 more lines (--range 3-, or --limit 0 for all)"));
    }
}
