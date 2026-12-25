//! The allow-list of a git call as `q gates source` prints it (hooks/lib/git-call-policy.mjs).

use kit_store::writer_env::WRITER_ENV;

const ALLOWED_CONFIG: &[&str] = &[
    "core.quotepath", "core.autocrlf", "core.safecrlf", "core.longpaths", "user.name", "user.email", "commit.gpgsign",
    "protocol.file.allow",
];
const ALLOWED_CONFIG_PREFIXES: &[&str] = &["color.", "advice."];
/// Build and engine settings git never reads, nor anything git launches. Only a literal value counts.
const ALLOWED_ENV_PREFIXES: &[&str] = &["CARGO_", "BEVY_", "RUST_", "WGPU_"];
/// Exact names only: a longer name keeps the refusal.
const ALLOWED_ENV_NAMES: &[&str] = &[WRITER_ENV];

fn globbed(prefixes: &[&str]) -> Vec<String> {
    prefixes.iter().map(|p| format!("{p}*")).collect()
}

/// The lists in one paragraph, as `q gates source` prints them.
pub fn git_allow_rule() -> String {
    let config = ALLOWED_CONFIG.join(", ");
    let prefixes = globbed(ALLOWED_CONFIG_PREFIXES).join(", ");
    let mut names = globbed(ALLOWED_ENV_PREFIXES);
    names.extend(ALLOWED_ENV_NAMES.iter().map(|n| n.to_string()));
    let names = names.join(", ");
    format!("a git call is judged precisely only when it stays on the allow-list: a built-in subcommand; global options -C <dir>, --no-pager, -P, --no-optional-locks, --literal-pathspecs and -c with {config}, {prefixes}; no environment assigned in front of it, exported in the command, or (bare) assigned to a name already in the environment (PATH, HOME, XDG_CONFIG_HOME, GIT_*), except {names} set to literal values; any other git call (an alias, an external git-x program, --exec-path, --git-dir, --work-tree, --config-env, an include or core.* key, an environment prefix, submodule foreach, for-each-repo, filter-branch, difftool or mergetool with a tool or command, a rebase --exec or bisect run whose command cannot be read) is refused while another writer is live in the checkout: write the call plainly, with a built-in command and those options")
}
