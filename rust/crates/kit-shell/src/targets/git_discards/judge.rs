//! What one git subcommand takes: its named files, and the operand text that may take more.

use std::collections::HashSet;
use std::sync::LazyLock;

use kit_base::jspath::{resolve, Style};
use kit_base::Env;
use regex::Regex;

use super::WHOLE_TREE;
use crate::git_subcommand::GitCommand;
use crate::shell_segments::to_path;
use crate::targets::pattern;

const STASH_ACTIONS: [&str; 11] =
    ["list", "show", "pop", "apply", "drop", "clear", "branch", "create", "store", "export", "import"];
const LOCAL_CHANGES: &str = "every tracked file with local changes";
const INTEGRATION: &str = "every tracked file with local changes: an autostash or a rebase moves them out of the work tree";
const CONFIG_CHANGE: &str = "git configuration, which every writer of this checkout shares";
const PATHSPEC_FROM_FILE: &str = "--pathspec-from-file";
const CONFIG_SCOPE_FLAGS: [&str; 4] = ["--global", "--local", "--system", "--worktree"];
const CONFIG_ORIGIN_FLAGS: [&str; 2] = ["--show-origin", "--show-scope"];
const CONFIG_READ_WITH_ARGUMENT: [&str; 4] = ["--get", "--get-all", "--get-regexp", "get"];
const CONFIG_READ_ALONE: [&str; 3] = ["--list", "-l", "list"];

static GLOB_OR_MAGIC: LazyLock<Regex> = LazyLock::new(|| pattern(r"[*?\[\]]|^:"));
static UNRESOLVED: LazyLock<Regex> = LazyLock::new(|| pattern(r"[$`]"));
// A `)` glued to `list` or `show` (`(git stash list).Count`) closes a group; git refuses any such word as an action.
static CLOSED_READ: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:list|show)\)"));

/// A call that takes something another writer could lose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discard {
    pub verb: String,
    /// The operands that name one file, as written.
    pub files: Vec<String>,
    /// Empty when every operand names one file, else the operand text that does not.
    pub sweep: String,
    /// Refused whether or not another writer is live.
    pub always: bool,
}

/// Git's arguments split into the flag names given and the operands before and after `--`.
#[derive(Default)]
pub(super) struct Parsed {
    pub flags: HashSet<String>,
    /// The `--long` names alone, as written.
    pub long: HashSet<String>,
    pub operands: Vec<String>,
    pub dashed: Vec<String>,
    pub pathspec_file: String,
    pub separated: bool,
}

impl Parsed {
    pub(super) fn has(&self, flag: &str) -> bool {
        self.flags.contains(flag)
    }

    fn named(&self) -> Vec<String> {
        self.operands.iter().chain(&self.dashed).cloned().collect()
    }
}

// A flag that takes a value swallows the next token. A short one ends its bundle's letters: what follows it is its
// value, and it swallows the next token only when nothing does.
pub(super) fn parse(args: &[String], short_values: &str, long_values: &[&str]) -> Parsed {
    let mut out = Parsed::default();
    let mut i = 0;
    while i < args.len() {
        let token = args[i].as_str();
        if out.separated {
            out.dashed.push(token.to_string());
        } else if token == "--" {
            out.separated = true;
        } else if token.starts_with('-') && token.len() > 1 {
            let mut value_follows = false;
            if let Some(long) = token.strip_prefix("--") {
                let name = long.split('=').next().unwrap_or("").to_string();
                out.long.insert(name.clone());
                out.flags.insert(name);
            } else {
                for (at, letter) in token.char_indices().skip(1) {
                    out.flags.insert(letter.to_string());
                    if short_values.contains(letter) {
                        value_follows = at + letter.len_utf8() == token.len();
                        break;
                    }
                }
            }
            if token.starts_with(PATHSPEC_FROM_FILE) {
                out.pathspec_file = match token.split_once('=') {
                    Some((_, file)) => file.to_string(),
                    None => args.get(i + 1).cloned().unwrap_or_default(),
                };
            }
            let takes = if token.starts_with("--") {
                token == PATHSPEC_FROM_FILE || long_values.contains(&token)
            } else {
                value_follows
            };
            if takes {
                i += 1;
            }
        } else {
            out.operands.push(token.to_string());
        }
        i += 1;
    }
    out
}

struct Place<'a> {
    dir: &'a str,
    cwd: &'a str,
    env: &'a Env,
}

impl Place<'_> {
    fn resolved(&self, path: &str) -> String {
        resolve(Style::native(), self.cwd, &[&to_path(self.dir, self.env), &to_path(path, self.env)])
    }
}

// The call's judgement: its named files, and a sweep when an operand is wide or the paths come from a file.
fn judged(verb: &str, parsed: &Parsed, named: Vec<String>, place: &Place) -> Discard {
    let mut files = Vec::new();
    let mut sweep = if named.is_empty() { WHOLE_TREE.to_string() } else { String::new() };
    for operand in named {
        let wide = GLOB_OR_MAGIC.is_match(&operand)
            || UNRESOLVED.is_match(&operand)
            || operand.ends_with(['\\', '/'])
            || operand == "."
            || operand == ".."
            || std::fs::metadata(place.resolved(&operand)).is_ok_and(|m| m.is_dir());
        if !wide {
            files.push(operand);
        } else if sweep.is_empty() {
            sweep = operand;
        }
    }
    if parsed.has("pathspec-from-file") {
        let from = if parsed.pathspec_file.is_empty() { "a file" } else { &parsed.pathspec_file };
        sweep = format!("paths read from {from}");
    }
    Discard { verb: verb.to_string(), files, sweep, always: false }
}

fn swept(verb: &str, what: &str, always: bool) -> Discard {
    Discard { verb: verb.to_string(), files: Vec::new(), sweep: what.to_string(), always }
}

pub(super) fn forced(parsed: &Parsed) -> bool {
    parsed.has("f") || parsed.has("force")
}

fn dry_run(parsed: &Parsed) -> bool {
    parsed.has("n") || parsed.has("dry-run")
}

fn clean_of(args: &[String], place: &Place) -> Option<Discard> {
    let parsed = parse(args, "e", &["--exclude"]);
    (!dry_run(&parsed)).then(|| judged("git clean", &parsed, parsed.named(), place))
}

fn remove_of(args: &[String], place: &Place) -> Option<Discard> {
    let parsed = parse(args, "", &[]);
    let named = parsed.named();
    let unnamed = named.is_empty() && !parsed.has("pathspec-from-file");
    if !forced(&parsed) || parsed.has("cached") || dry_run(&parsed) || unnamed {
        return None;
    }
    Some(judged("git rm -f", &parsed, named, place))
}

pub(super) fn reads_or_restores_stash(args: &[String]) -> bool {
    let first = args.first().map_or("", String::as_str);
    STASH_ACTIONS.contains(&first) || CLOSED_READ.is_match(first)
}

// `git stash [push|save] [-u|-a] [-m msg] [-- pathspec...]`; `save` takes its message as a bare word, never a pathspec.
// Git reads an action only as the FIRST token after `stash`; with an option first the call is a push whatever follows.
fn stash_of(args: &[String], place: &Place) -> Option<Discard> {
    let parsed = parse(args, "m", &["--message"]);
    if reads_or_restores_stash(args) {
        return None;
    }
    let action = args.first().map_or("", String::as_str);
    let action = if action == "push" || action == "save" { action } else { "" };
    let pathspecs: Vec<String> = if action == "save" {
        parsed.dashed.clone()
    } else {
        let skip = usize::from(action == "push");
        parsed.operands.iter().skip(skip).chain(&parsed.dashed).cloned().collect()
    };
    let untracked = ["u", "a", "include-untracked", "all"].iter().any(|f| parsed.has(f));
    let mut found = judged(if untracked { "git stash -u" } else { "git stash" }, &parsed, pathspecs, place);
    // An option first makes the call a push whatever words follow: bare words are no pathspec, so the call is wide.
    if action.is_empty() && !parsed.operands.is_empty() && found.sweep.is_empty() {
        found.sweep = parsed.operands.join(" ");
    }
    Some(found)
}

// `git pull` and `git rebase` stash, rewrite or move every tracked file with local changes, whatever the configuration.
fn integration_of(verb: &str, args: &[String]) -> Discard {
    let autostash = parse(args, "", &[]).has("autostash");
    let verb = if autostash { format!("{verb} --autostash") } else { verb.to_string() };
    swept(&verb, INTEGRATION, autostash)
}

// Git configuration is shared by every writer of the checkout, so the READ side is an exact allowlist over the raw
// tokens and a `git config` call is a sweep unless every token fits it.
pub(super) fn plain_config_read(args: &[String]) -> bool {
    let mut tokens: Vec<&str> = args.iter().map(String::as_str).collect();
    if tokens.first().is_some_and(|t| CONFIG_SCOPE_FLAGS.contains(t)) {
        tokens.remove(0);
    }
    let mut origins = HashSet::new();
    while tokens.first().is_some_and(|t| CONFIG_ORIGIN_FLAGS.contains(t) && !origins.contains(t)) {
        origins.insert(tokens.remove(0));
    }
    match tokens.as_slice() {
        [only] => CONFIG_READ_ALONE.contains(only),
        [read, argument] => CONFIG_READ_WITH_ARGUMENT.contains(read) && !argument.starts_with('-'),
        _ => false,
    }
}

// `git checkout [<rev>] -- <path>...`, or `git checkout <path>` when the operand exists on disk; -f overwrites all.
fn checkout_of(args: &[String], place: &Place) -> Option<Discard> {
    let parsed = parse(args, "bB", &["--orphan", "--conflict", "--track"]);
    if forced(&parsed) {
        return Some(swept("git checkout -f", LOCAL_CHANGES, false));
    }
    if ["b", "B", "orphan", "p", "patch"].iter().any(|f| parsed.has(f)) {
        return None;
    }
    let paths: Vec<String> = if parsed.separated {
        parsed.dashed.clone()
    } else {
        parsed.operands.iter().filter(|p| std::fs::metadata(place.resolved(p)).is_ok()).cloned().collect()
    };
    if paths.is_empty() && !parsed.has("pathspec-from-file") {
        return None;
    }
    Some(judged("git checkout", &parsed, paths, place))
}

/// True when a `git restore` writes the index alone: `--staged` without `--worktree` (or a shortened spelling) or `-W`.
pub(super) fn index_only(parsed: &Parsed) -> bool {
    let work_tree = parsed.has("W") || parsed.long.iter().any(|f| !f.is_empty() && "worktree".starts_with(f.as_str()));
    (parsed.has("staged") || parsed.has("S")) && !work_tree
}

// `git restore [--source=<rev>] [--staged] [--worktree] <path>...`: the work tree is written unless only the index is.
fn restore_of(args: &[String], place: &Place) -> Option<Discard> {
    let parsed = parse(args, "s", &["--source"]);
    let named = parsed.named();
    let unnamed = named.is_empty() && !parsed.has("pathspec-from-file");
    if index_only(&parsed) || parsed.has("p") || parsed.has("patch") || unnamed {
        return None;
    }
    // Only the bare form `git restore -- <path>...` carries the verb a main thread may lift; any option is another verb.
    let verb = if parsed.flags.is_empty() { "git restore" } else { "git restore (with options)" };
    Some(judged(verb, &parsed, named, place))
}

/// The forcing form of a call that overwrites local changes only then, as its verb; `None` for another subcommand.
pub(super) fn forcing_of(sub: &str, parsed: &Parsed) -> Option<(&'static str, bool)> {
    let first = parsed.operands.first().map_or("", String::as_str);
    Some(match sub {
        "switch" => ("git switch -f", forced(parsed) || parsed.has("discard-changes")),
        "checkout-index" => ("git checkout-index -f", forced(parsed)),
        "read-tree" => ("git read-tree -u", parsed.has("u") && (parsed.has("reset") || parsed.has("m"))),
        "worktree" => ("git worktree remove --force", first == "remove" && forced(parsed)),
        "submodule" => ("git submodule update --force", first == "update" && forced(parsed)),
        _ => return None,
    })
}

/// The call's judgement: `None` when it removes nothing a writer could lose.
pub fn git_discard(git: &GitCommand, cwd: &str, env: &Env) -> Option<Discard> {
    let args = git.args.as_slice();
    let place = Place { dir: &git.dir, cwd, env };
    match git.sub.as_str() {
        "clean" => clean_of(args, &place),
        "rm" => remove_of(args, &place),
        "stash" => stash_of(args, &place),
        "checkout" => checkout_of(args, &place),
        "restore" => restore_of(args, &place),
        "reset" => parse(args, "", &[]).has("hard").then(|| swept("git reset --hard", LOCAL_CHANGES, false)),
        "pull" => Some(integration_of("git pull", args)),
        "rebase" => Some(integration_of("git rebase", args)),
        "merge" => Some(integration_of("git merge", args)),
        "config" => (!plain_config_read(args)).then(|| swept("git config", CONFIG_CHANGE, false)),
        sub => {
            let (verb, forces) = forcing_of(sub, &parse(args, "", &[]))?;
            forces.then(|| swept(verb, LOCAL_CHANGES, false))
        }
    }
}
