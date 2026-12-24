//! The build line with this agent's writer name: where a Cargo manifest is tracked, the whole prefix a cargo call needs.

use std::fs;
use std::io::ErrorKind;

use hook_core::Call;
use kit_base::file_memo::FileMemo;
use kit_base::jspath::{self, Style};
use kit_base::{exec, git_index, jstext, repo_fs, Env};
use kit_broker::build_wrap::shimmed_command;
use kit_store::agent_gate_guide::{build_prefix_line, builds_run_line};

const MANIFEST: &[u8] = b"Cargo.toml";
const CARGO_MANIFESTS: [&str; 3] = ["ls-files", "--", ":(glob)**/Cargo.toml"];
const SHIM_DIR: [&str; 2] = ["bin", "build-shims"];

/// `None` when git failed.
fn ask_git(root: &str, env: &Env) -> Option<bool> {
    let listed = exec::git_try(&CARGO_MANIFESTS, root, env);
    listed.ok.then(|| !jstext::trim(&listed.out).is_empty())
}

/// True when the repo tracks a Cargo manifest. Git is started only for an index the files cannot tell, once per change
/// of it.
fn tracks_a_manifest(root: &str, env: &Env) -> bool {
    static ANSWERS: FileMemo<Option<bool>> = FileMemo::new();
    let Some(index) = repo_fs::index_file(root) else { return ask_git(root, env).unwrap_or(false) };
    let look = || match fs::read(&index) {
        Ok(bytes) => match git_index::tracked_paths(&bytes) {
            Some(paths) => Some(paths.iter().any(|path| path.rsplit(|byte| *byte == b'/').next() == Some(MANIFEST))),
            None => ask_git(root, env),
        },
        Err(error) if error.kind() == ErrorKind::NotFound => Some(false),
        Err(_) => ask_git(root, env),
    };
    // A git that failed is asked again, not remembered as a no.
    (*ANSWERS.get(&index, look)).or_else(|| ask_git(root, env)).unwrap_or(false)
}

/// Empty without a writer.
pub fn build_line(call: &Call, root: &str, writer: &str) -> String {
    let shim_dir = jspath::join(Style::native(), &[&call.kit_root, SHIM_DIR[0], SHIM_DIR[1]]);
    let shim = |command: &str, who: &str| {
        // The JavaScript prints `null` for a command that needs no shim.
        shimmed_command(command, "Bash", &shim_dir, who, &call.cwd, &call.env).unwrap_or_else(|| "null".to_string())
    };
    if tracks_a_manifest(root, &call.env) {
        build_prefix_line(writer, &shim)
    } else {
        builds_run_line(writer, &shim)
    }
}
