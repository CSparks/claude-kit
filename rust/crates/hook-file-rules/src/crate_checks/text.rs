//! Reading a cargo command line and what cargo printed.

use std::path::Path;

use kit_base::jspath::{dirname, resolve, Style};
use kit_base::jstext;
use kit_shell::command_lead::{command_word_index, WalkOptions};
use kit_shell::shell_segments::segments;

use crate::pattern::lazy;

const CHECK_ARG: &str = "check";
const NO_RUN: &str = "--no-run";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compile {
    pub args: Vec<String>,
    /// A test run: it fails only on a compile error, a failing test having compiled.
    pub compile_only: bool,
    /// The segment index, for the compile's directory after a `cd`.
    pub at: usize,
}

/// Every compile a cargo line does, in order: check, build, clippy and test. The cargo word is found past env
/// assignments and wrappers.
pub fn cargo_compiles(command: &str) -> Vec<Compile> {
    let mut found = Vec::new();
    for (at, part) in segments(command, "").parts.iter().enumerate() {
        let line = lazy!(r"^(?:[A-Za-z_][A-Za-z0-9_]*={NS}*{S}+)*").replace(jstext::trim(&part.text), "");
        let all: Vec<&str> = lazy!(r"{S}+").split(&line).collect();
        let lead = command_word_index(&all, &WalkOptions { extra_wrapper: None, operands: &[], strict: false });
        let words = &all[lead.unwrap_or(0)..];
        let cargo = lazy!(r"(?:^|[\\/])(?i-u:cargo)(?i-u:\.exe)?$").is_match(words.first().copied().unwrap_or(""));
        let Some(verb) = words.iter().skip(1).find(|w| !w.starts_with('+')) else { continue };
        let compile_only = matches!(*verb, "test" | "t");
        if !cargo || !(compile_only || matches!(*verb, "check" | "c" | "clippy" | "build" | "b")) {
            continue;
        }
        let from = words.iter().position(|w| w == verb).unwrap_or(0);
        let redirect = lazy!(r"^[0-9]*>");
        let args: Vec<String> = words[from..].iter().filter(|w| !redirect.is_match(w)).map(|w| w.to_string()).collect();
        let args = if compile_only {
            let end = args.iter().position(|w| w == "--").unwrap_or(args.len());
            let kept = args[..end].iter().skip(1).filter(|w| *w != NO_RUN).cloned();
            std::iter::once(CHECK_ARG.to_string()).chain(kept).collect()
        } else {
            args
        };
        found.push(Compile { args, compile_only, at });
    }
    found
}

/// Whether a command's exit status speaks for every compile in it: one segment, or segments joined by `&&` alone, or
/// by `|` too under `pipefail`.
pub fn exit_covers_every_compile(command: &str, pipefail: bool) -> bool {
    let split = segments(command, "");
    !split.ambiguous() && split.parts.iter().skip(1).all(|s| s.after == "&&" || (pipefail && s.after == "|"))
}

pub fn cargo_compile(command: &str) -> Option<Compile> {
    cargo_compiles(command).into_iter().next()
}

/// `['check', '-p', 'x']` for a cargo compile line.
pub fn crate_check_args(command: &str) -> Option<Vec<String>> {
    cargo_compile(command).map(|c| c.args)
}

/// Whether cargo's text shows a failure.
pub fn outcome_failed(output: &str, compile_only: bool) -> bool {
    if compile_only {
        lazy!(r"(?-u:\b)error\[E[0-9]+\]:|could not compile|aborting due to").is_match(output)
    } else {
        lazy!(r"(?-u:\b)error(?:\[E[0-9]+\])?:|could not compile|aborting due to").is_match(output)
    }
}

/// The first `--> path:line:col` of each error diagnostic, never one under its notes, which may point into a crate that
/// compiles; and the sites of the short format's error lines.
fn error_sites(output: &str) -> Vec<String> {
    let mut sites = Vec::new();
    let mut in_error = false;
    for line in lazy!(r"\r?\n").split(output) {
        if let Some(header) = lazy!(r"^{S}*((?i-u:error|warning))(?:\[(?i-u:[A-Z])[0-9]+\])?:").captures(line) {
            in_error = header[1].eq_ignore_ascii_case("error");
        } else if lazy!(r"^{S}*(?:note|help):").is_match(line) {
            in_error = false;
        }
        if in_error {
            if let Some(arrow) = lazy!(r"^{S}*-->{S}+({NS}+?):[0-9]+:[0-9]+").captures(line) {
                sites.push(arrow[1].to_string());
                in_error = false;
            }
        }
        if let Some(short) = lazy!(r"^({NS}+?):[0-9]+:[0-9]+:{S}+error").captures(line) {
            sites.push(short[1].to_string());
        }
    }
    sites
}

/// The absolute paths of the files error diagnostics name, each found from `cwd` or a folder above it.
pub fn error_files(output: &str, cwd: &str) -> Vec<String> {
    let style = Style::native();
    let mut found: Vec<String> = Vec::new();
    for site in error_sites(output) {
        let mut dir = resolve(style, cwd, &[]);
        loop {
            let path = resolve(style, cwd, &[&dir, &site]);
            if Path::new(&path).exists() {
                if !found.contains(&path) {
                    found.push(path);
                }
                break;
            }
            let parent = dirname(style, &dir);
            if parent == dir {
                break;
            }
            dir = parent;
        }
    }
    found
}

/// True when the output shows a process ended by a signal or a timeout.
pub fn was_killed(output: &str) -> bool {
    lazy!(r"(?i-u)\((?:exit (?:code|status)): (?:124|137|143|0xc000013a)\)|\bexit=(?:124|137|143)\b|\(signal: (?:9|15)\b|\bSIG(?:TERM|KILL)\b")
        .is_match(output)
}

/// True when the linker could not open its output file another process holds.
pub fn was_link_locked(output: &str) -> bool {
    lazy!(r"(?i-u)\bLNK1104\b|cannot open file|being used by another process|os error 32\b").is_match(output)
}
