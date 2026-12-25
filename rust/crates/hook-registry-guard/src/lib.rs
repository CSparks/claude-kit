//! PreToolUse (Write|Edit|Bash|PowerShell): an agent never writes the machine registry,
//! `~/.claude/claude-kit-projects.json` (hooks/registry-guard.mjs).
//!
//! A shell command is judged by a smaller rule than the JavaScript's write scan: a part of it that names the file must
//! be a plain read. Missed: a name built from pieces, a variable or a glob, and a script file that names it.

use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Verdict};
use kit_shell::command_lead::{command_word_index, WalkOptions};
use kit_shell::shell_lexer::{words, LexOptions};
use kit_shell::shell_segments::{blind_segments, segments, shell_of_tool};
use kit_store::block_triage::triage_footer;
use regex::Regex;

pub const CHECK: &dyn Check = &RegistryGuard;

const REGISTRY_FILE: &str = "claude-kit-projects.json";
const REGISTRY_IN_PLACE: &str = ".claude/claude-kit-projects.json";
const FILE_TOOLS: &[&str] = &["Write", "Edit", "MultiEdit"];
/// Commands that write no file they are given; a redirect is judged apart.
const READERS: &[&str] = &[
    "cat", "head", "tail", "type", "get-content", "gc", "grep", "rg", "findstr", "select-string", "sls", "less", "more", "jq", "ls",
    "dir", "stat", "wc", "diff", "cmp", "file", "test", "[", "get-item", "test-path", "resolve-path", "echo", "printf", "git", "q", "t", "cap", "builds",
];
/// The kit's own commands, run through node, whose arguments are text.
const KIT_SCRIPTS: &[&str] = &["q.mjs", "t.mjs", "cap.mjs"];

/// A redirect whose target word holds the file's name.
static REDIRECTED_ONTO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)>[>|]?\s*(?:"[^"]*claude-kit-projects\.json|'[^']*claude-kit-projects\.json|[^\s;&|<>"']*(?:"[^"]*")?[^\s;&|<>"']*claude-kit-projects\.json)"#)
        .expect("a fixed pattern")
});

/// PowerShell's `$name =` before the command whose output it keeps.
static ASSIGNED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\$[\w:]+\s*=\s*").expect("a fixed pattern"));

pub struct RegistryGuard;

fn names_registry(text: &str) -> bool {
    text.as_bytes().windows(REGISTRY_FILE.len()).any(|part| part.eq_ignore_ascii_case(REGISTRY_FILE.as_bytes()))
}

fn base(word: &str) -> String {
    let name = word.rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
    name.strip_suffix(".exe").map_or_else(|| name.clone(), str::to_string)
}

/// A copy that reads the registry in place and writes elsewhere. A copy kept under the same name may go back over it.
fn copies_away(args: &[String]) -> bool {
    let to = args.iter().position(|w| w.len() > 1 && "-destination".starts_with(&w.to_ascii_lowercase())).map(|at| at + 1);
    let to = to.or_else(|| args.iter().rposition(|w| !w.starts_with('-')));
    let into_folder = args.iter().any(|w| w.starts_with("-t") || w.starts_with("--target-directory"));
    !into_folder
        && to.and_then(|at| args.get(at)).is_some_and(|w| !names_registry(w))
        && args.iter().filter(|w| names_registry(w)).all(|w| w.replace('\\', "/").to_ascii_lowercase().contains(REGISTRY_IN_PLACE))
}

/// `python -m json.tool <file>`; a second file is written.
fn prints_json(args: &[String]) -> bool {
    matches!(args, [m, tool, rest @ ..] if m == "-m" && tool == "json.tool"
        && !rest.iter().filter(|w| !w.starts_with('-')).skip(1).any(|w| names_registry(w)))
}

fn is_plain_read(segment: &str, options: LexOptions) -> bool {
    if REDIRECTED_ONTO.is_match(segment) {
        return false;
    }
    let assigned = if options.shell == "powershell" { ASSIGNED.find(segment).map_or(0, |found| found.end()) } else { 0 };
    let tokens = words(&segment[assigned..], options);
    let mut words: Vec<String> = tokens.into_iter().filter(|t| !t.redirect).map(|t| t.literal).collect();
    let Some(at) = command_word_index(&words, &WalkOptions::default()) else { return false };
    let args = words.split_off(at + 1);
    let tool = words.pop().map_or_else(String::new, |w| base(&w));
    if words.iter().any(|w| names_registry(w)) {
        return false;
    }
    match tool.as_str() {
        "sed" => !args.iter().any(|w| w.starts_with("-i") || w.starts_with("--in-place")),
        "node" => args.first().is_some_and(|script| KIT_SCRIPTS.contains(&base(script).as_str())),
        "cp" | "copy" | "cpi" | "copy-item" => copies_away(&args),
        "python" | "python3" | "py" => prints_json(&args),
        tool => READERS.contains(&tool),
    }
}

fn writes_registry(command: &str, shell: &str) -> bool {
    if !names_registry(command) {
        return false;
    }
    let read = segments(command, shell);
    let options = LexOptions { shell, blind: read.ambiguous(), flat: false };
    let parts = if read.ambiguous() { blind_segments(command) } else { read.parts };
    parts.iter().any(|part| names_registry(&part.text) && !is_plain_read(&part.text, options))
}

fn refusal(call: &Call, what: &str) -> Answer {
    Answer::refuse(format!(
        "\nBLOCKED: {what}\n  The registry names the kit-owned backup roots land-patch trusts, the kit data root and the excluded trees: an agent never changes it.\n  Reading it is fine (the Read tool). A change it needs is the maintainer's, made outside the session: say what is needed and stop.\n{}",
        triage_footer(&call.transcript())
    ))
}

impl Check for RegistryGuard {
    fn name(&self) -> &'static str {
        "registry-guard"
    }

    fn check_id(&self) -> &'static str {
        "registry-write"
    }

    fn run(&self, call: &Call) -> Verdict {
        let tool = call.payload.tool_name();
        if FILE_TOOLS.contains(&tool) {
            let file = call.payload.file_path();
            if base(file) == REGISTRY_FILE {
                return Ok(refusal(call, &format!("this call writes the machine registry ({file}).")));
            }
        } else if writes_registry(call.payload.command(), shell_of_tool(tool)) {
            return Ok(refusal(call, &format!("this command names the machine registry ({REGISTRY_FILE}) and is not a plain read of it.")));
        }
        Ok(Answer::pass())
    }
}

#[cfg(test)]
mod tests;
