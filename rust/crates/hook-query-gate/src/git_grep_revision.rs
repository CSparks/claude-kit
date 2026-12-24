//! The revisions a `git grep` searches, and the `q code --rev` line that answers it (hooks/lib/git-grep-revision.mjs).

use std::sync::LazyLock;

use kit_base::runner::{run_program, Program};
use kit_base::Env;
use kit_shell::judges::search_targets::search_paths;
use kit_store::agent_gate_guide::use_tree;
use regex::Regex;

use crate::text::{pattern, trunc, unquote};

static QUOTE_FREE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9A-Za-z_./@~^-]+$"));

const RESOLVE_LIMIT_MS: u64 = 5000;

/// Whether git names a commit by the operand; starts `git rev-parse`.
fn names_commit(operand: &str, cwd: &str, env: &Env) -> bool {
    let commit = format!("{operand}^{{commit}}");
    let args = ["rev-parse", "--verify", "--quiet", commit.as_str()];
    run_program(&Program { program: "git", args: &args, cwd, env, stdin: None, limit_ms: Some(RESOLVE_LIMIT_MS) }).succeeded()
}

/// The operands before `--`, after the pattern, that name a commit of the repository at `cwd`.
pub fn grep_revisions(args: &[String], cwd: &str, env: &Env) -> Vec<String> {
    let before = &args[..args.iter().position(|a| a == "--").unwrap_or(args.len())];
    search_paths(before, false)
        .iter()
        .map(|a| unquote(a).to_string())
        .filter(|o| !o.is_empty() && !o.starts_with('-') && names_commit(o, cwd, env))
        .collect()
}

/// The pathspecs: after `--`, else the operands that are no revision.
pub fn grep_pathspecs(args: &[String], revisions: &[String]) -> Vec<String> {
    match args.iter().position(|a| a == "--") {
        Some(dashes) => args[dashes + 1..].iter().map(|a| unquote(a).to_string()).collect(),
        None => search_paths(args, false).iter().map(|a| unquote(a).to_string()).filter(|o| !revisions.contains(o)).collect(),
    }
}

fn quoted(text: &str) -> String {
    if QUOTE_FREE.is_match(text) {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

pub fn revision_line(q: &str, searched: Option<&str>, regex: bool, revision: &str, paths: &[String]) -> String {
    let scope: String = paths.iter().map(|p| format!(" --path {}", quoted(p))).collect();
    let text = searched.filter(|s| !s.is_empty()).map_or_else(|| "<text>".to_string(), quoted);
    format!("node \"{q}\" code {text}{} --rev {}{scope}", if regex { " --regex" } else { "" }, quoted(revision))
}

/// The refused call and the classified search it holds.
pub struct RevisionSearch<'a> {
    pub command: &'a str,
    pub pattern: Option<&'a str>,
    pub regex: bool,
    pub args: &'a [String],
    pub q: &'a str,
    pub cwd: &'a str,
}

/// The refusal of a `git grep` of a revision, "" when the call names none.
pub fn revision_msg(search: &RevisionSearch, env: &Env) -> String {
    let revisions = grep_revisions(search.args, search.cwd, env);
    let Some(revision) = revisions.first() else { return String::new() };
    let paths = grep_pathspecs(search.args, std::slice::from_ref(revision));
    let exact = revision_line(search.q, search.pattern, search.regex, revision, &paths);
    [
        String::new(),
        "BLOCKED: grepping the committed source to discover code.".to_string(),
        format!("  {}", trunc(search.command)),
        String::new(),
        use_tree(Some(&exact), search.q),
        String::new(),
        format!("Exact equivalent:  {exact}"),
        "q code --rev reads the files as committed at that revision, straight from git, with no checkout; hits read path@rev:line. Without --rev q searches the working tree.".to_string(),
        String::new(),
    ]
    .join("\n")
}
