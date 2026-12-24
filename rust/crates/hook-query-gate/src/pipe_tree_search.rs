//! A search fed a whole set of source files through a pipe (hooks/lib/pipe-tree-search.mjs).

use std::sync::LazyLock;

use kit_shell::js;
use kit_shell::judges::search_targets::search_paths;
use kit_shell::judges::store_search::has_glob;
use kit_shell::shell_segments::Segment;
use kit_store::dispatch::code_index_extract::classify;
use regex::Regex;

use crate::text::{base_name, pattern, trunc, unquote};

static SEARCH: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:grep|egrep|fgrep|rg|ag|ack|select-string|sls)$"));
static PS_SEARCH: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:select-string|sls)$"));
static READ: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:cat|head|tail|type|get-content|gc)$"));
static LISTER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:find|fd|ls|dir|tree|get-childitem|gci)$"));
static PS_PATH_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^-(?:literal)?path$"));
static SCRATCH: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)(?:^|[\\/])scratchpad(?:[\\/]|$)"));
static TOKEN: LazyLock<Regex> = LazyLock::new(|| pattern(r#""[^"]*"|'[^']*'|[^{S}]+"#));
static GLOB_EXT: LazyLock<Regex> = LazyLock::new(|| pattern(r"\*(\.[A-Za-z0-9]+)$"));

/// Every path of `args` sits in a session scratchpad.
pub fn targets_only_scratch<S: AsRef<str>>(args: &[S]) -> bool {
    let paths: Vec<&str> = args.iter().map(|a| unquote(a.as_ref())).filter(|a| a.contains(['\\', '/'])).collect();
    !paths.is_empty() && paths.iter().all(|a| SCRATCH.is_match(a))
}

struct PipedCall {
    text: String,
    after: &'static str,
    tool: String,
    args: Vec<String>,
    via_xargs: bool,
}

fn parse_call(segment: &Segment) -> PipedCall {
    let mut words: Vec<&str> = TOKEN.find_iter(js::trim(&segment.text)).map(|m| m.as_str()).collect();
    let mut via_xargs = false;
    if words.first().is_some_and(|w| base_name(unquote(w)) == "xargs") {
        via_xargs = true;
        words.remove(0);
        while words.first().is_some_and(|w| w.starts_with('-')) {
            words.remove(0);
        }
    }
    let mut tool = base_name(unquote(words.first().copied().unwrap_or("")));
    if tool == "git" && words.get(1).is_some_and(|w| unquote(w) == "ls-files") {
        tool = "ls-files".to_string();
    }
    PipedCall {
        text: js::trim(&segment.text).to_string(),
        after: segment.after,
        tool,
        args: words.iter().skip(1).map(|w| unquote(w).to_string()).collect(),
        via_xargs,
    }
}

fn lists(call: &PipedCall) -> bool {
    LISTER.is_match(&call.tool) || call.tool == "ls-files" || (call.tool == "rg" && call.args.iter().any(|a| a == "--files"))
}

fn has_file_operand(call: &PipedCall) -> bool {
    if PS_SEARCH.is_match(&call.tool) {
        call.args.iter().any(|a| PS_PATH_FLAG.is_match(a))
    } else {
        !search_paths(&call.args, false).is_empty()
    }
}

/// A reader that streams many files: a glob operand, or no operand with a lister before it.
fn reads_many(call: &PipedCall, before: Option<&PipedCall>) -> bool {
    READ.is_match(&call.tool)
        && (call.args.iter().any(|a| has_glob(a)) || (call.args.iter().all(|a| a.starts_with('-')) && before.is_some_and(lists)))
}

/// Files of a kind the index does not hold are build output, not source.
fn not_source(calls: &[&PipedCall]) -> bool {
    let tokens: Vec<&String> = calls.iter().flat_map(|c| &c.args).collect();
    let hints: Vec<&str> = tokens.iter().filter_map(|t| GLOB_EXT.captures(t)).filter_map(|c| c.get(1)).map(|m| m.as_str()).collect();
    (!hints.is_empty() && hints.iter().all(|h| classify(&format!("x{h}")).is_none())) || targets_only_scratch(&tokens)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Piped {
    pub search: String,
    pub feeder: String,
}

/// The piece that searches and the one feeding it.
pub fn piped_tree_search(parts: &[Segment]) -> Option<Piped> {
    let calls: Vec<PipedCall> = parts.iter().map(parse_call).collect();
    (1..calls.len()).find_map(|i| {
        let call = &calls[i];
        if call.after != "|" || !SEARCH.is_match(&call.tool) || has_file_operand(call) {
            return None;
        }
        let feeder = &calls[i - 1];
        let before = i.checked_sub(2).map(|at| &calls[at]);
        let fed = if call.via_xargs {
            lists(feeder)
        } else {
            (PS_SEARCH.is_match(&call.tool) && lists(feeder)) || reads_many(feeder, before)
        };
        let both: Vec<&PipedCall> = std::iter::once(feeder).chain(before).collect();
        (fed && !not_source(&both)).then(|| Piped { search: call.text.clone(), feeder: feeder.text.clone() })
    })
}

pub fn piped_tree_msg(piped: &Piped, exact: &[String], q: &str) -> String {
    let mut lines = vec![
        String::new(),
        "BLOCKED: searching a set of source files through a pipe (the file list or glob feeds the search).".to_string(),
        format!("  {}  |  {}", trunc(&piped.feeder), trunc(&piped.search)),
        String::new(),
    ];
    lines.extend_from_slice(exact);
    lines.extend([
        "The same discovery, ranked and compact:".to_string(),
        format!("  node \"{q}\" code <text> [--lang L] [--path P] [--regex -i -w -C 2]"),
        String::new(),
        "Still allowed:".to_string(),
        format!("  one named file:         node \"{q}\" code <text> --dir <file>   (or the Read tool)"),
        "  a command's own output: cargo test 2>&1 | grep -E 'test result|FAILED' | tail -20   (head, tail, cut, wc filter output freely)".to_string(),
        format!("  logs and scratch files: node \"{q}\" code <text> --dir <path>"),
        "If q ERRORS or answers wrongly: HARD STOP — `cap bug <what failed>`, then fix it (KIT-T236).".to_string(),
        String::new(),
    ]);
    lines.join("\n")
}
