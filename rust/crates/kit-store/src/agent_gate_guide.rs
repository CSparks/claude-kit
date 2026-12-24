//! What a subagent does instead of the shell forms the gates refuse (hooks/lib/agent-gate-guide.mjs).

use std::sync::LazyLock;

use kit_base::jstext;
use regex::Regex;
use serde_json::Value;

use crate::dispatch::limits::FILE_HARD;
use crate::dispatch::JS_SPACE;

/// `shimmedCommand(command, "Bash", undefined, writer)` of hooks/lib/build-wrap.mjs, which lives above this crate.
pub type Shim<'a> = &'a dyn Fn(&str, &str) -> String;

pub const DECISION_SEARCH_STEP: &str = "q gates question --check-text \"<q>\"";

pub const REPLACEMENT_TITLE: &str = "=== REFUSED SHELL SEARCH OR READ? CALL THIS INSTEAD (one line per intent) ===";

pub const REPLACEMENT_TABLE: [&str; 4] = [
    "- A pattern in ONE named file: `q code <text> --dir <file>` (q scans any file, indexed or not); never a shell grep, rg, awk or sed.",
    "- An excerpt of ONE named file or saved log: the Read tool, file_path, offset and limit; inside a shell command `q lines <file> --range A-B` (-N: the last N); never head, tail, sed -n or cat.",
    "- A saved run output under target/: `builds --result <run id>` (exit, time, output tail), or the Read tool with offset and limit on that file.",
    "- A tree, directory or glob: `q code <text>`, `q sym <name>`, `q file <glob>`; a work-store item (.ai): `q show <id>`.",
];

pub const BASELINE_ROUTE: [&str; 5] = [
    "A baseline (does it fail without my change?) is never a stash of the shared tree:",
    "  1. take it before your first edit, or read the number the last commit message or the ticket Notes already records;",
    "  2. read the old code with `git show HEAD:<path>` (a read);",
    "  3. stash only files you wrote: `git stash push -m <note> -- <each file you wrote>`, run the check, `git stash pop` (a bare stash, a directory or a glob is refused while another writer is live);",
    "  4. otherwise raise it to the coordinator, who runs it when no other writer is live.",
];

pub const TEST_STATUS_FORM: &str = "set -o pipefail; node hooks/<name>.test.mjs 2>&1 | grep -E 'FAIL|failed'; echo \"exit=$?\"";

pub const PROBE_ROUTE: &str = "A probe that runs a kit hook goes in a named test file (`hooks/<name>.test.mjs`, using `hook()` of test-harness.mjs; delete a temporary one after), never a scratch script: check hook-entry-run refuses that.";

pub const BUILD_AND_MEASURE_FORM: &str = "cargo build --release && <measure command>";

const RUN_FORM: &str = "builds --run \"<command>\" --out target/<file> --timeout 170 --tool-timeout 180";
const RUN_RESULT: &str = "a run's output: builds --result <run id> (exit, time and output tail)";
const USE: &str = "USE:";

pub fn replacement_table_text() -> String {
    format!("{REPLACEMENT_TITLE}\n{}", REPLACEMENT_TABLE.join("\n"))
}

pub fn conflict_and_size_line() -> String {
    format!("- A conflict: Edit the markers, `git add`; never checkout `--theirs`/`--ours`. Past {FILE_HARD} lines: a new module.")
}

pub fn build_routes() -> Vec<String> {
    vec![
        format!("- Build then measure is one chain, `{BUILD_AND_MEASURE_FORM}`: no `;`, pipe or filter on the build."),
        "- A cargo target folder lies inside the workspace being built, or outside every source tree.".to_string(),
    ]
}

/// The lines handed to a subagent at start.
pub fn gate_guide() -> Vec<String> {
    let mut lines = vec![REPLACEMENT_TITLE.to_string()];
    lines.extend(REPLACEMENT_TABLE.map(str::to_string));
    lines.extend(
        [
            "- Changing source: the Edit tool (replace_all for a rename) or Write; never sed -i, perl -i, a redirect, tee, a heredoc or `node -e` on a repo file.",
            "- A git call goes in a call of its own, never after `export`, `set` or another environment assignment (check source-shell-write).",
            "- A saved log is one named file: search it in a call after the one that wrote it; a folder of logs (target/) is `q code <text> --dir <folder>`.",
            "- Filtering a command's own output inline stays allowed, with no file in between: `cargo test 2>&1 | grep -E 'FAILED'`.",
            "- Never gated, because q has no index there: a grep run on a remote host and any path outside every registered codebase.",
            "- A long work-store item: `q show <id> > <scratchpad>/<id>.md`, then Read that copy (check store-grep).",
        ]
        .map(str::to_string),
    );
    lines.extend(build_routes());
    lines.push(conflict_and_size_line());
    lines.push(format!("- A test call's exit status: `{TEST_STATUS_FORM}`; never `${{PIPESTATUS[0]}}` or a filler heredoc (check hook-entry-run)."));
    lines.push("- An edit and the test or build run that measures it go in separate messages, edit first.".to_string());
    lines.push(format!("- {PROBE_ROUTE}"));
    lines.push("- A baseline (does it fail without my change?) is never a stash of the shared tree: take it before your first edit, read `git show HEAD:<path>`, or stash only files you wrote, by name; else ask the coordinator.".to_string());
    lines.push("- A gate that stopped reasonable work is recorded: `gate-strictness mark <check-id> stopped \"<what>\"`.".to_string());
    lines
}

/// The `builds --run` line carrying one agent's writer name; empty without a writer.
pub fn builds_run_line(writer: &str, shim: Shim) -> String {
    if writer.is_empty() {
        return String::new();
    }
    format!("- A `builds --run` or `--wait` call carries your writer name in front, with no git command in the same call: `{}` (check build-wrap).", shim(RUN_FORM, writer))
}

/// A Cargo repo's one build line for a subagent: the whole prefix build-wrap accepts.
pub fn build_prefix_line(writer: &str, shim: Shim) -> String {
    if writer.is_empty() {
        return String::new();
    }
    let shimmed = shim("cargo build", writer);
    let prefix = shimmed.strip_suffix("cargo build").map_or(shimmed.as_str(), |head| head.trim_end_matches(jstext::is_space));
    format!("- Paste before any cargo or `builds --run`/`--wait` command, no git in that call: `{prefix}` (check build-wrap).")
}

/// The accepted form of a cargo call for one writer (session|agent).
pub fn cargo_call_line(writer: &str, shim: Shim) -> String {
    if writer.is_empty() {
        return String::new();
    }
    format!("- A foreground cargo call carries this prefix: `{}` (check build-wrap).", shim("cargo build", writer))
}

struct Reads {
    sed_range: Regex,
    sed_line: Regex,
    awk_range: Regex,
    awk_line: Regex,
    head: Regex,
    tail: Regex,
}

static READS: LazyLock<Reads> = LazyLock::new(|| {
    let s = format!("[{JS_SPACE}]");
    let regex = |p: String| Regex::new(&p).expect("fixed pattern");
    Reads {
        sed_range: regex(format!(r#"(?-u:\b)sed{s}+-n{s}+['"]?([0-9]+),([0-9]+)p"#)),
        sed_line: regex(format!(r#"(?-u:\b)sed{s}+-n{s}+['"]?([0-9]+)p"#)),
        awk_range: regex(format!(r"(?-u:\b)NR{s}*>=?{s}*([0-9]+){s}*&&{s}*NR{s}*<=?{s}*([0-9]+)")),
        awk_line: regex(format!(r"(?-u:\b)NR{s}*=={s}*([0-9]+)")),
        head: regex(format!(r"(?-u:\b)head{s}+(?:-n{s}*)?-?([0-9]+)")),
        tail: regex(format!(r"(?-u:\b)tail{s}+(?:-n{s}*)?-?([0-9]+)")),
    }
});

enum Asked {
    Range(String, String),
    Head(String),
    Tail(String),
}

fn asked(text: &str) -> Option<Asked> {
    let r = &*READS;
    let two = |re: &Regex| re.captures(text).map(|m| Asked::Range(m[1].to_string(), m[2].to_string()));
    let one = |re: &Regex| re.captures(text).map(|m| m[1].to_string());
    two(&r.sed_range)
        .or_else(|| two(&r.awk_range))
        .or_else(|| one(&r.sed_line).or_else(|| one(&r.awk_line)).map(|n| Asked::Range(n.clone(), n)))
        .or_else(|| one(&r.head).map(Asked::Head))
        .or_else(|| one(&r.tail).map(Asked::Tail))
}

/// The Read offset and limit a head, tail, sed -n or awk line read asked for.
pub fn read_range(text: &str, file: &str) -> Option<String> {
    let number = |digits: &str| digits.parse::<f64>().unwrap_or(f64::NAN);
    asked(text).map(|read| match read {
        Asked::Range(from, to) => format!("offset {from}, limit {}", jstext::number_text(number(&to) - number(&from) + 1.0)),
        Asked::Head(count) => format!("offset 1, limit {count}"),
        Asked::Tail(count) => format!("offset = its line count (wc -l {file}) minus {count}"),
    })
}

/// The `q lines --range` value of the same read; "A-B" when unknown.
pub fn lines_range(text: &str) -> String {
    let r = &*READS;
    let one_line = || r.sed_line.captures(text).or_else(|| r.awk_line.captures(text)).map(|m| m[1].to_string());
    let span = r.sed_range.captures(text).or_else(|| r.awk_range.captures(text)).map(|m| format!("{}-{}", &m[1], &m[2]));
    span.or_else(one_line)
        .or_else(|| r.head.captures(text).map(|m| format!("1-{}", &m[1])))
        .or_else(|| r.tail.captures(text).map(|m| format!("-{}", &m[1])))
        .unwrap_or_else(|| "A-B".to_string())
}

fn quoted(text: &str) -> String {
    jstext::to_json(&Value::from(text))
}

fn shell_lines(file: &str, texts: &[&str]) -> String {
    let range = texts.iter().map(|t| lines_range(t)).find(|r| r != "A-B").unwrap_or_else(|| "A-B".to_string());
    format!("; inside a shell command: q lines {} --range {range}", quoted(file))
}

/// The USE line of a refused pattern search of one file.
pub fn use_search(exact: &str, log: bool) -> String {
    if log {
        format!("{USE} {exact}; {RUN_RESULT}")
    } else {
        format!("{USE} {exact}")
    }
}

/// The USE line of a refused excerpt read of one file; `texts` is the command, then its chain.
pub fn use_read(file: &str, texts: &[&str], log: bool) -> String {
    let range = texts.iter().find_map(|t| read_range(t, file)).unwrap_or_else(|| "offset and limit for the lines wanted".to_string());
    let (path, shell) = (quoted(file), shell_lines(file, texts));
    if log {
        format!("{USE} the Read tool on that log, file_path {path}, {range}{shell}; {RUN_RESULT}")
    } else {
        format!("{USE} Read tool: file_path {path}, {range}{shell}")
    }
}

/// The USE line of a refusal of a tree-wide search.
pub fn use_tree(exact: Option<&str>, q: &str) -> String {
    match exact.filter(|e| !e.is_empty()) {
        Some(exact) => format!("{USE} {exact}"),
        None => format!("{USE} node \"{q}\" code <text> [--path <dir>]  (or q sym <name>, q file <glob>)"),
    }
}

/// The USE line of a refused search or read of the work store.
pub fn use_store(show: Option<&str>, fts: Option<&str>, q: &str) -> String {
    if let Some(show) = show.filter(|s| !s.is_empty()) {
        return format!("{USE} {show}  (a pattern inside it: {show} > <scratchpad file>, then the Grep tool on that copy)");
    }
    match fts.filter(|f| !f.is_empty()) {
        Some(fts) => format!("{USE} {fts}"),
        None => format!("{USE} node \"{q}\" fts <terms>"),
    }
}

pub fn use_run_result() -> &'static str {
    "USE: builds --result <run id>  (the run's exit, time and output tail; the id is the one `builds --run` printed)"
}

pub fn write_tool_line(path: &str) -> String {
    format!("Write tool: file_path {}, content (the whole new file).", quoted(path))
}

pub fn edit_tool_line(path: &str) -> String {
    format!("Edit tool: file_path {}, old_string -> new_string for each substitution (replace_all: true for a global s///g); one Edit per file.", quoted(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_range_a_refused_read_asked_for_is_named() {
        assert_eq!(read_range("sed -n '20,70p' f", "f").as_deref(), Some("offset 20, limit 51"));
        assert_eq!(read_range("awk 'NR==5' f", "f").as_deref(), Some("offset 5, limit 1"));
        assert_eq!(read_range("head -40 f", "f").as_deref(), Some("offset 1, limit 40"));
        assert_eq!(read_range("tail -n 30 f", "f").as_deref(), Some("offset = its line count (wc -l f) minus 30"));
        assert_eq!(read_range("cat f", "f"), None);
        assert_eq!(lines_range("awk 'NR>=10 && NR<=20' f"), "10-20");
        assert_eq!(lines_range("tail -n30 f"), "-30");
        assert_eq!(lines_range("cat f"), "A-B");
    }

    #[test]
    fn use_lines_quote_the_file_and_the_shim_prefix_is_cut() {
        assert_eq!(use_read("a b", &["cat a b", "head -n 5"], false), "USE: Read tool: file_path \"a b\", offset 1, limit 5; inside a shell command: q lines \"a b\" --range 1-5");
        let shim = |command: &str, writer: &str| format!("export W='{writer}'; {command}");
        assert_eq!(build_prefix_line("s|a", &shim), "- Paste before any cargo or `builds --run`/`--wait` command, no git in that call: `export W='s|a';` (check build-wrap).");
        assert_eq!(cargo_call_line("", &shim), "");
        assert_eq!(gate_guide().len(), 19);
    }
}
