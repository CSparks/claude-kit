//! Classifies one git command segment as an operation that multiplies branches or checkouts (hooks/lib/branch-ops.mjs).
//! Pure over its words: the caller answers what a name is through [`Lookups`] and resolves a clone against the
//! filesystem.
//!
//! Stricter than the JavaScript (DIFFERENCES.md): `checkout -t/--track`, an attached `-b<name>`, `--orphan=`, a
//! creating flag or a branch before a bare trailing `--`, a checkout of a branch only a remote has, and
//! `stash branch` are refused.

use kit_shell::shell_lexer::{words, LexOptions};

const GLOBAL_VALUE_OPTS: &[&str] = &["-C", "-c", "--git-dir", "--work-tree", "--namespace"];
const BRANCH_DELETE: &[&str] = &["-d", "-D", "--delete"];
const BRANCH_RENAME_COPY: &[&str] = &["-m", "-M", "-c", "-C", "--move", "--copy"];
const BRANCH_READONLY: &[&str] = &[
    "-l", "--list", "-a", "--all", "-r", "--remotes", "-v", "-vv", "--verbose", "--show-current", "--contains",
    "--no-contains", "--merged", "--no-merged", "--points-at", "--sort", "--format", "-u", "--set-upstream-to",
    "--unset-upstream", "--edit-description",
];
const CLONE_VALUE_OPTS: &[&str] = &[
    "-o", "--origin", "-b", "--branch", "-u", "--upload-pack", "--reference", "--reference-if-able",
    "--separate-git-dir", "--depth", "--shallow-since", "--shallow-exclude", "-c", "--config", "-j", "--jobs",
    "--filter", "--template", "--server-option", "--bundle-uri",
];

/// What the repo the segment acts in knows about a name.
pub struct Lookups<'a> {
    /// `refs/heads/<name>` exists.
    pub is_branch: &'a dyn Fn(&str) -> bool,
    /// No local branch, but a remote has `<name>`: `git checkout <name>` would create it.
    pub is_remote_only: &'a dyn Fn(&str) -> bool,
    /// `main`, `master` or the remote's default branch.
    pub is_default: &'a dyn Fn(&str) -> bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Allowed,
    /// The operation, as `git …`.
    Flip(String),
    /// `dest` is empty when the command names none.
    Clone { src: String, dest: String },
}

/// The word values the lexer reads, by the same shell rules as the segment split.
pub fn tokenize(text: &str, shell: &str) -> Vec<String> {
    words(text, LexOptions::shell(shell)).into_iter().map(|word| word.value).collect()
}

/// The subcommand (empty when none) and the words after it, git's global options skipped.
pub fn subcommand(toks: &[String]) -> (&str, &[String]) {
    let mut i = 0;
    while i < toks.len() {
        if GLOBAL_VALUE_OPTS.contains(&toks[i].as_str()) {
            i += 2;
        } else if toks[i].starts_with('-') {
            i += 1;
        } else {
            break;
        }
    }
    match toks.get(i) {
        Some(sub) => (sub, &toks[i + 1..]),
        None => ("", &[]),
    }
}

fn opt_name(word: &str) -> &str {
    word.split('=').next().unwrap_or("")
}

fn show(sub: &str, rest: &[String]) -> Verdict {
    Verdict::Flip(kit_base::jstext::trim(&format!("git {sub} {}", rest.join(" "))).to_string())
}

fn switch(rest: &[String], lookups: &Lookups) -> Verdict {
    let args: Vec<&String> = rest.iter().filter(|t| *t != "-h" && *t != "--help").collect();
    if args.is_empty() {
        return Verdict::Allowed;
    }
    let creates = args.iter().any(|t| matches!(opt_name(t), "-c" | "-C" | "--create" | "--force-create" | "--orphan"));
    match args.iter().find(|t| !t.starts_with('-')) {
        Some(target) if !creates && !target.is_empty() && (lookups.is_default)(target) => Verdict::Allowed,
        _ => show("switch", rest),
    }
}

/// A short option group holding `-b`, `-B` or `-t` (`-qb`, `-bname`), or the long form of creating or tracking.
fn checkout_creates(word: &str) -> bool {
    if word.starts_with("--") {
        return matches!(opt_name(word), "--orphan" | "--track");
    }
    let Some(group) = word.strip_prefix('-') else { return false };
    group.chars().take_while(char::is_ascii_alphabetic).any(|c| matches!(c, 'b' | 'B' | 't'))
}

fn checkout(rest: &[String], lookups: &Lookups) -> Verdict {
    let dashes = rest.iter().position(|t| t == "--");
    let options = &rest[..dashes.unwrap_or(rest.len())];
    let operand = options.iter().find(|t| !t.starts_with('-') && !t.is_empty());
    let leaves_main = |known: &dyn Fn(&str) -> bool| {
        operand.filter(|name| known(name) && !(lookups.is_default)(name)).map(|name| Verdict::Flip(format!("git checkout {name}")))
    };
    // What the JavaScript refuses is said as it says it; the stricter rules answer only what it lets through.
    if dashes.is_none() {
        if rest.iter().any(|t| matches!(t.as_str(), "-b" | "-B" | "--orphan")) {
            return show("checkout", rest);
        }
        if let Some(flip) = leaves_main(lookups.is_branch) {
            return flip;
        }
    }
    if options.iter().any(|t| checkout_creates(t)) {
        return show("checkout", rest);
    }
    // Words after `--` are files to restore; a bare trailing `--` restores nothing and the checkout switches.
    if dashes.is_some_and(|at| at + 1 < rest.len()) {
        return Verdict::Allowed;
    }
    leaves_main(&|name| (lookups.is_branch)(name) || (lookups.is_remote_only)(name)).unwrap_or(Verdict::Allowed)
}

fn branch(rest: &[String]) -> Verdict {
    let opts: Vec<&str> = rest.iter().filter(|t| t.starts_with('-')).map(|t| opt_name(t)).collect();
    if opts.iter().any(|o| BRANCH_DELETE.contains(o)) {
        return Verdict::Allowed;
    }
    if opts.iter().any(|o| BRANCH_RENAME_COPY.contains(o)) {
        return show("branch", rest);
    }
    if opts.iter().any(|o| BRANCH_READONLY.contains(o)) || rest.iter().all(|t| t.starts_with('-')) {
        return Verdict::Allowed;
    }
    show("branch", rest)
}

fn clone(rest: &[String]) -> Verdict {
    let mut positional: Vec<&String> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        let word = &rest[i];
        if word == "--" {
            positional.extend(&rest[i + 1..]);
            break;
        }
        if word.starts_with('-') {
            if CLONE_VALUE_OPTS.contains(&word.as_str()) {
                i += 1;
            }
        } else {
            positional.push(word);
        }
        i += 1;
    }
    match positional.first() {
        Some(src) => Verdict::Clone { src: src.to_string(), dest: positional.get(1).map_or_else(String::new, |d| d.to_string()) },
        None => Verdict::Allowed,
    }
}

pub fn classify_git_segment(toks: &[String], lookups: &Lookups) -> Verdict {
    let (sub, rest) = subcommand(toks);
    let first = rest.first().map(String::as_str);
    match sub {
        "switch" => switch(rest, lookups),
        "checkout" => checkout(rest, lookups),
        "branch" => branch(rest),
        "worktree" if first == Some("add") => show("worktree", rest),
        "stash" if first == Some("branch") => show("stash", rest),
        "clone" => clone(rest),
        _ => Verdict::Allowed,
    }
}

#[cfg(test)]
mod tests;
