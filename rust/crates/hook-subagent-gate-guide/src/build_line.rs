//! The build line with this agent's writer name: where a Cargo manifest is tracked, the whole prefix a cargo call needs.

use hook_core::Call;
use kit_base::jspath::{self, Style};
use kit_base::{exec, jstext};
use kit_broker::build_wrap::shimmed_command;
use kit_store::agent_gate_guide::{build_prefix_line, builds_run_line};

const CARGO_MANIFESTS: [&str; 3] = ["ls-files", "--", ":(glob)**/Cargo.toml"];
const SHIM_DIR: [&str; 2] = ["bin", "build-shims"];

/// Empty without a writer.
pub fn build_line(call: &Call, root: &str, writer: &str) -> String {
    let shim_dir = jspath::join(Style::native(), &[&call.kit_root, SHIM_DIR[0], SHIM_DIR[1]]);
    let shim = |command: &str, who: &str| {
        // The JavaScript prints `null` for a command that needs no shim.
        shimmed_command(command, "Bash", &shim_dir, who, &call.cwd, &call.env).unwrap_or_else(|| "null".to_string())
    };
    if jstext::trim(&exec::git(&CARGO_MANIFESTS, root, &call.env)).is_empty() {
        builds_run_line(writer, &shim)
    } else {
        build_prefix_line(writer, &shim)
    }
}
