//! PreToolUse (Write|Edit|Bash|PowerShell): an agent never writes the machine registry,
//! `~/.claude/claude-kit-projects.json` (hooks/registry-guard.mjs).
//!
//! A shell command is judged by a smaller rule than the JavaScript's write scan: a part of it that names the file must
//! be a plain read. Missed: a name built from pieces, a variable or a glob, and a script file that names it.

use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Verdict};
use kit_shell::shell_segments::{blind_segments, segments, shell_args, shell_of_tool};
use kit_store::block_triage::triage_footer;
use regex::Regex;

pub const CHECK: &dyn Check = &RegistryGuard;

const REGISTRY_FILE: &str = "claude-kit-projects.json";
const FILE_TOOLS: &[&str] = &["Write", "Edit", "MultiEdit"];
/// Commands that write no file they are given; a redirect is judged apart.
const READERS: &[&str] = &[
    "cat", "head", "tail", "type", "get-content", "gc", "grep", "rg", "findstr", "select-string", "sls", "less", "more", "jq", "ls",
    "dir", "stat", "wc", "test", "[", "get-item", "test-path", "resolve-path", "echo", "printf", "git", "q", "t", "cap", "builds",
];
/// The kit's own commands, run through node, whose arguments are text.
const KIT_SCRIPTS: &[&str] = &["q.mjs", "t.mjs", "cap.mjs"];

/// A redirect whose target word holds the file's name.
static REDIRECTED_ONTO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)>[>|]?\s*(?:"[^"]*claude-kit-projects\.json|'[^']*claude-kit-projects\.json|[^\s;&|<>"']*(?:"[^"]*")?[^\s;&|<>"']*claude-kit-projects\.json)"#)
        .expect("a fixed pattern")
});

pub struct RegistryGuard;

fn names_registry(text: &str) -> bool {
    text.as_bytes().windows(REGISTRY_FILE.len()).any(|part| part.eq_ignore_ascii_case(REGISTRY_FILE.as_bytes()))
}

fn base(word: &str) -> String {
    let name = word.rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
    name.strip_suffix(".exe").map_or_else(|| name.clone(), str::to_string)
}

fn is_plain_read(segment: &str) -> bool {
    if REDIRECTED_ONTO.is_match(segment) {
        return false;
    }
    let words = shell_args(segment);
    let mut rest = words.iter().skip_while(|w| w.contains('=') && !w.starts_with('-') && !names_registry(w));
    let Some(tool) = rest.next().map(|w| base(w)) else { return false };
    match tool.as_str() {
        "sed" => !rest.any(|w| w.starts_with("-i") || w.starts_with("--in-place")),
        "node" => rest.next().is_some_and(|script| KIT_SCRIPTS.contains(&base(script).as_str())),
        tool => READERS.contains(&tool),
    }
}

fn writes_registry(command: &str, shell: &str) -> bool {
    if !names_registry(command) {
        return false;
    }
    let read = segments(command, shell);
    let parts = if read.ambiguous() { blind_segments(command) } else { read.parts };
    parts.iter().any(|part| names_registry(&part.text) && !is_plain_read(&part.text))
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
