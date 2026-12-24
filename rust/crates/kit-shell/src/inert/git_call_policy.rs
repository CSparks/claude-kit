//! The allow-list a git call must stay inside to be judged precisely. Git can be redirected in more ways than any list
//! names, so a call is judged by the rules for its subcommand only when every part of it is on the list; any other call
//! is refused while another writer is live in the checkout, with the part that was not on the list named.
//!
//! Allowed: a built-in subcommand (a subcommand-less call runs nothing); the global options of [`ALLOWED_FLAGS`], `-c`
//! only for an allowed key; no environment variable assigned in front of the call, named in the command, or (bare)
//! assigned when the name is already in the environment, except the allowed names set to literal values. A git call that
//! runs a command from somewhere unknown is off the list.

mod environment;

use kit_base::Env;
use kit_store::writer_env::WRITER_ENV;

use super::git_run_commands::git_run_commands;
use crate::git_subcommand::{GitCommand, GitOption};
use crate::lead_command_walk::nested_segments;
use environment::environment_problem;

const BUILTIN: &[&str] = &[
    "add", "am", "annotate", "apply", "archive", "bisect", "blame", "branch", "bugreport", "bundle", "cat-file",
    "check-attr", "check-ignore", "check-mailmap", "check-ref-format", "checkout", "checkout-index", "cherry",
    "cherry-pick", "clean", "clone", "column", "commit", "commit-graph", "commit-tree", "config", "count-objects",
    "credential", "describe", "diagnose", "diff", "diff-files", "diff-index", "diff-tree", "difftool", "fast-export",
    "fast-import", "fetch", "fetch-pack", "filter-branch", "fmt-merge-msg", "for-each-ref", "for-each-repo",
    "format-patch", "fsck", "gc", "get-tar-commit-id", "grep", "hash-object", "help", "hook", "init",
    "interpret-trailers", "log", "ls-files", "ls-remote", "ls-tree", "mailinfo", "mailsplit", "maintenance", "merge",
    "merge-base", "merge-file", "merge-index", "merge-tree", "mergetool", "mktag", "mktree", "multi-pack-index", "mv",
    "name-rev", "notes", "pack-objects", "pack-redundant", "pack-refs", "patch-id", "prune", "prune-packed", "pull",
    "push", "range-diff", "read-tree", "rebase", "reflog", "remote", "repack", "replace", "request-pull", "rerere",
    "reset", "restore", "rev-list", "rev-parse", "revert", "rm", "send-email", "shortlog", "show", "show-branch",
    "show-index", "show-ref", "sparse-checkout", "stash", "status", "stripspace", "submodule", "switch",
    "symbolic-ref", "tag", "unpack-file", "unpack-objects", "update-index", "update-ref", "update-server-info", "var",
    "verify-commit", "verify-pack", "verify-tag", "version", "whatchanged", "worktree", "write-tree",
];
const ALLOWED_FLAGS: &[&str] = &["-C", "-c", "--no-pager", "-P", "--no-optional-locks", "--literal-pathspecs"];
pub const ALLOWED_CONFIG: &[&str] = &[
    "core.quotepath", "core.autocrlf", "core.safecrlf", "core.longpaths", "user.name", "user.email", "commit.gpgsign",
    "protocol.file.allow",
];
pub const ALLOWED_CONFIG_PREFIXES: &[&str] = &["color.", "advice."];
pub const ALLOWED_ASSIGNED_NAMES: &[&str] = &[];
/// Build and engine settings git never reads, nor anything git launches. Only a literal value counts.
pub const ALLOWED_ENV_PREFIXES: &[&str] = &["CARGO_", "BEVY_", "RUST_", "WGPU_"];
/// Exact names only: a longer name keeps the refusal.
pub const ALLOWED_ENV_NAMES: &[&str] = &[WRITER_ENV];

fn allowed_name(name: &str) -> bool {
    ALLOWED_ASSIGNED_NAMES.contains(&name)
        || ALLOWED_ENV_NAMES.contains(&name)
        || ALLOWED_ENV_PREFIXES.iter().any(|p| name.starts_with(p))
}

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

fn option_problem(option: &GitOption) -> Option<String> {
    let GitOption { flag, value } = option;
    if !ALLOWED_FLAGS.contains(&flag.as_str()) {
        let given = if value.is_empty() { String::new() } else { format!("={value}") };
        return Some(format!("global option {flag}{given}"));
    }
    if flag == "-c" {
        let key = value.split('=').next().unwrap_or("");
        let lower = key.to_lowercase();
        let allowed = ALLOWED_CONFIG.contains(&lower.as_str())
            || ALLOWED_CONFIG_PREFIXES.iter().any(|p| lower.starts_with(p));
        if !allowed {
            return Some(format!("git config key {key} given with -c"));
        }
    }
    None
}

/// What a git call stands in.
#[derive(Clone, Copy)]
pub struct GitLine<'a> {
    /// The words before `git` in its segment.
    pub lead: &'a [String],
    /// The whole command.
    pub raw: &'a str,
    pub shell: &'a str,
    /// The quoting of the line is not trusted.
    pub blind: bool,
    pub env: &'a Env,
}

/// Empty, or the part of the call that is not on the allow-list.
pub fn git_call_problem(git: &GitCommand, line: &GitLine) -> String {
    if git.sub.is_empty() {
        return String::new();
    }
    if !BUILTIN.contains(&git.sub.as_str()) {
        return format!("git {}, which is not a built-in git command (an alias or an external program)", git.sub);
    }
    if let Some(problem) = git.options.iter().find_map(option_problem) {
        return problem;
    }
    let run = git_run_commands(git, line.blind);
    if !run.problem.is_empty() {
        return run.problem;
    }
    environment_problem(line, &nested_segments(line.raw, line.shell))
}
