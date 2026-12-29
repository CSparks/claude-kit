//! The refusal texts of a one-file search or line read (hooks/lib/one-file-search.mjs).

use kit_base::Env;
use kit_shell::js;
use kit_shell::shell_segments::{cd_target, segments};
use kit_store::agent_gate_guide::{read_range, use_read, use_run_result, use_search};

use crate::chain_producer::producer_lines;
use crate::index_answerable::{index_equivalent, path_arg, quote, Place};
use crate::one_file_search::{Found, FINISHED_LOG_FILE, LOG_FILE};
use crate::registry_target::{registry_file_target, registry_line};
use crate::text::{json, trunc};

/// The lines of a test log that say how a run went.
const TEST_LOG_PATTERN: &str = "FAIL|panicked|test result";
const LOG_CONTEXT_LINES: u32 = 5;
const STILL_ALLOWED: &str =
    "a grep on a remote host (ssh host 'grep ...') and any path outside every registered codebase (scratchpads, temp dirs, home files)";
const CHAINED_LINE: &str = "In a chained command (&&, ;, |) keep the other segments in Bash as written; only the search segment becomes the call above.";

/// One refused segment.
pub struct Refused<'a> {
    pub found: Found,
    pub command: &'a str,
    /// The whole call.
    pub chain: &'a str,
    /// The files as written.
    pub named: Vec<String>,
    pub place: Place<'a>,
}

fn is_log(files: &[String]) -> bool {
    files.iter().any(|f| LOG_FILE.is_match(f))
}

fn own<const N: usize>(lines: [&str; N]) -> Vec<String> {
    lines.iter().map(ToString::to_string).collect()
}

/// The pipelines of a chain, each as written.
fn pipelines(chain: &str) -> Vec<String> {
    let parts = segments(chain, "");
    if parts.ambiguous() {
        return Vec::new();
    }
    let mut out: Vec<Vec<&str>> = Vec::new();
    for part in &parts.parts {
        match out.last_mut() {
            Some(last) if part.after == "|" => last.push(js::trim(&part.text)),
            _ => out.push(vec![js::trim(&part.text)]),
        }
    }
    out.into_iter()
        .map(|p| p.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" | "))
        .filter(|p| !p.is_empty())
        .collect()
}

/// Names the other work of a chained call as not run.
fn chained_line(command: &str, chain: &str, env: &Env) -> String {
    let refused = js::trim(command);
    let others: Vec<String> =
        pipelines(chain).into_iter().filter(|p| !p.contains(refused) && cd_target(p, env).is_empty()).collect();
    if others.is_empty() {
        return CHAINED_LINE.to_string();
    }
    format!(
        "NOTHING in this call ran: only the segment above is refused, yet {} did not run either. Rerun {}: keep the other segments in Bash as written; only the refused segment becomes the call above.",
        others.iter().map(|p| format!("`{}`", trunc(p))).collect::<Vec<_>>().join(", "),
        if others.len() == 1 { "it" } else { "them" }
    )
}

fn finished_log_lines(file: &str) -> Vec<String> {
    vec![
        format!("{file} is the build runner's end-of-run log, one line per run. FIRST:"),
        "  The last ended runs: builds --ended [N]  (run id, exit, time, agent, command).".to_string(),
        "  One run: builds --result <run id>  (its exit, its time and the tail of its output).".to_string(),
        format!("  Its last lines: Read tool, file_path {}, offset = its line count (wc -l {}) minus the lines wanted;", json(file), path_arg(file)),
        "  the whole file is past the Read tool's size limit, so always give an offset.".to_string(),
        String::new(),
    ]
}

/// A saved log or build output leads with q code on that one file.
fn log_lead_lines(exact: &str) -> Vec<String> {
    vec![
        "This is a log or build output. FIRST: q code on that one file (it scans any file on demand), in a call of its own after the Bash call that wrote it:".to_string(),
        format!("  {exact}"),
        "  or the Read tool (offset, limit); next time filter the producing command inline (cargo test 2>&1 | grep -E 'FAIL|panicked|test result').".to_string(),
        String::new(),
    ]
}

/// The block for a line-range read.
pub fn read_file_msg(refused: &Refused, env: &Env) -> String {
    let Refused { found, command, chain, named, place } = refused;
    let (files, q) = (&found.files, place.q);
    let first = files.first().map_or("", String::as_str);
    let finished = files.len() == 1 && FINISHED_LOG_FILE.is_match(first);
    let log = is_log(files) && !finished;
    let read_log = format!("node \"{q}\" code {} --regex --dir {} -C {LOG_CONTEXT_LINES}", quote(TEST_LOG_PATTERN), quote(first));
    let named_first = named.first().map_or("", String::as_str);
    let mut lines = own(["", "BLOCKED: a line-range read of a named file with a shell text tool (Read shows any line range of it)."]);
    lines.extend([
        format!("  {}", trunc(command)),
        String::new(),
        if finished { use_run_result().to_string() } else { use_read(first, &[command, chain], log) },
        String::new(),
    ]);
    if finished {
        lines.extend(finished_log_lines(first));
    } else if log {
        lines.extend(log_lead_lines(&read_log));
    }
    lines.extend(producer_lines(chain, named, "tail -n 40", &format!("the Read tool on {named_first}")));
    lines.extend([
        "Instead, call a tool, not Bash:".to_string(),
        format!("  Read tool: file_path {}, offset and limit for the lines wanted (the end of a file: its last lines by offset).", json(first)),
        format!("  {}", chained_line(command, chain, env)),
        format!("To search it: node \"{q}\" code <text> --dir {}.", quote(first)),
        String::new(),
        "Still allowed: filtering a command's own output (cargo test 2>&1 | tail -20), tail -f / -F following a running log,".to_string(),
        format!("{STILL_ALLOWED}."),
        String::new(),
    ]);
    lines.join("\n")
}

fn equivalent_line(refused: &Refused, searched: Option<&str>, regex: bool) -> String {
    let files = &refused.found.files;
    let q = refused.place.q;
    if let Some(dependency) = registry_file_target(&files.join(" ")) {
        return registry_line(dependency.spec.as_deref(), searched, q);
    }
    if let Some(exact) = index_equivalent(refused.command, refused.place, true) {
        return exact.q;
    }
    let text = searched.filter(|s| !s.is_empty()).map_or_else(|| "<text>".to_string(), quote);
    let dir = match files.as_slice() {
        [file] => quote(file),
        _ => "<file>".to_string(),
    };
    format!("node \"{q}\" code {text}{} --dir {dir}", if regex { " --regex" } else { "" })
}

/// A program over a log that selects by no pattern reads lines, so the Read tool is named first.
fn line_read_lead_lines(file: &str, chain: &str) -> Vec<String> {
    let range = read_range(chain, file).unwrap_or_else(|| "offset and limit for the lines wanted".to_string());
    vec![
        "This reads lines of a log, not a search. FIRST, a tool call of its own:".to_string(),
        format!("  Read tool: file_path {}, {range}  (Read numbers each line and cuts a long one itself).", json(file)),
        "  To find lines first: q code <text> --dir <that file> (-C 2 for context).".to_string(),
        String::new(),
    ]
}

/// The block for a pattern search.
pub fn one_file_msg(refused: &Refused, env: &Env) -> String {
    let Refused { found, command, chain, named, place } = refused;
    let (files, q) = (&found.files, place.q);
    let first = files.first().map_or("", String::as_str);
    let log = is_log(files);
    let own_pattern = found.pattern.as_deref().filter(|p| !p.is_empty());
    let searched = own_pattern
        .map(str::to_string)
        .or_else(|| index_equivalent(command, *place, true).map(|e| e.pattern).filter(|p| !p.is_empty()));
    let filter = found.filter.as_deref();
    let line_read = log && files.len() == 1 && filter.is_some() && own_pattern.is_none();
    let test_log = log && !line_read && searched.is_none();
    let exact = equivalent_line(refused, if test_log { Some(TEST_LOG_PATTERN) } else { searched.as_deref() }, found.regex || test_log);
    let title = if line_read {
        "BLOCKED: a line read of a named log with a text tool (the Read tool shows any line range of it)."
    } else {
        "BLOCKED: a pattern search of a named file with a text tool (q code searches any file; Read shows it)."
    };
    let mut lines = own(["", title]);
    lines.extend([
        format!("  {}", trunc(command)),
        String::new(),
        if line_read { use_read(first, &[chain], log) } else { use_search(&exact, log) },
        String::new(),
    ]);
    if line_read {
        lines.extend(line_read_lead_lines(first, chain));
    } else if log {
        lines.extend(log_lead_lines(&exact));
    }
    let piped = filter.map_or_else(|| format!("grep -E {}", quote(searched.as_deref().unwrap_or("<pattern>"))), str::to_string);
    let then = if filter.is_some() && own_pattern.is_none() {
        format!("the Read tool on {}", named.first().map_or("", String::as_str))
    } else {
        exact.clone()
    };
    lines.extend(producer_lines(chain, named, &piped, &then));
    lines.push(format!("Exact equivalent:  {exact}"));
    if files.len() > 1 {
        lines.push("  --dir takes one path: run it once per file, or scope with --path <dir> when they share one.".to_string());
    }
    lines.extend([
        "To read lines of it, call the Read tool, not Bash:".to_string(),
        format!(
            "  Read tool: file_path {}, offset and limit for a line range.",
            json(if files.len() == 1 { first } else { "<file>" })
        ),
        format!("  {}", chained_line(command, chain, env)),
        String::new(),
        "Reading a file or a line range is the Read tool (offset, limit); searching it is q code --dir.".to_string(),
        format!("Logs, build output, gitignored or sibling-checkout files: node \"{q}\" code <text> --dir <path> [-c|-l] [-i] [--regex] [-C 2]."),
        "Still allowed: filtering a command's own output (cargo test 2>&1 | grep -E 'test result|FAILED' | tail -20),".to_string(),
        format!("{STILL_ALLOWED}."),
        "The end of a broker run: `tail -n 0 -F target/broker/finished.log | grep --line-buffered -E \"<run ids>\"` in one Monitor (docs/wait-rule.md).".to_string(),
        "If q ERRORS or answers wrongly: HARD STOP — `cap bug <what failed>`, then fix it (KIT-T236).".to_string(),
        String::new(),
    ]);
    lines.join("\n")
}
