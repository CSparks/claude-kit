//! PreToolUse (Write|Edit|Bash|PowerShell): an agent never writes the machine registry,
//! `~/.claude/claude-kit-projects.json` (hooks/registry-guard.mjs).
//!
//! A shell command is judged by a smaller rule than the JavaScript's write scan ([`NamedFile`]).

use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Verdict};
use kit_shell::judges::named_file::{base, NamedFile};
use kit_shell::shell_segments::shell_of_tool;
use kit_store::block_triage::triage_footer;

pub const CHECK: &dyn Check = &RegistryGuard;

const REGISTRY_FILE: &str = "claude-kit-projects.json";
const FILE_TOOLS: &[&str] = &["Write", "Edit", "MultiEdit"];

static REGISTRY: LazyLock<NamedFile> = LazyLock::new(|| NamedFile::new(REGISTRY_FILE, ".claude/claude-kit-projects.json"));

pub struct RegistryGuard;

fn writes_registry(command: &str, shell: &str) -> bool {
    REGISTRY.is_written_by(command, shell)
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
