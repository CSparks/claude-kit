//! Which work trees a shell line rewrites, told from its commands: the git calls that move a work tree, the cargo commands
//! that write sources or manifests, the formatters and the kit's verbs that put source in place. A command whose writes
//! cannot be told (a script, a generator, a folder the line does not name) is not guessed at: it is named apart.
//!
//! The paths are the command's own words and nothing was approved yet, so the disk is asked only about a path that is local
//! by its text (`kit_base::local_path`): a share or device path is never opened, and its command cannot be told.

use kit_base::jspath::{self, is_absolute, Style};
use kit_base::local_path::is_local;
use kit_base::{paths, Env};
use kit_broker::slots::tree_hold::Tree;
use kit_shell::command_lead::{lead_index, WalkOptions};
use kit_shell::folder_moves::folders_per_segment;
use kit_shell::git_subcommand::{git_command, GitCommand};
use kit_shell::deeper_commands::{inner_runs, Deeper};
use kit_shell::lead_command_walk::{cleaned, command_tokens};
use kit_shell::shell_segments::{blind_segments, dequoted, segments, to_path};
use tree_changes::leads::{kind_of, Kind, Place};

/// Git subcommands that move the work tree whatever their arguments.
const GIT_MOVES: &[&str] = &["am", "bisect", "checkout-index", "cherry-pick", "filter-branch", "merge", "pull", "rebase", "revert"];
/// The options that keep `pull` and `merge` unable to discard work.
const SAFE_MERGE_OPTIONS: &[&str] = &["--ff-only", "--no-edit", "--no-rebase", "--quiet"];
const SAFE_SUBMODULE_OPTIONS: &[&str] = &["--init", "--recursive"];
const CARGO_SAFE: &[&str] = &["add", "fmt", "remove", "update"];
/// Git's global options that only name the folder.
const FOLDER_OPTIONS: &[&str] = &["-C", "--git-dir", "--work-tree"];
const GIT_DRY: &[&str] = &["--dry-run", "-n"];
/// `apply` writes nothing under these, unless `--apply` is given too.
const APPLY_READS: &[&str] = &["--cached", "--check", "--numstat", "--stat", "--summary"];
const RESET_MOVES: &[&str] = &["--hard", "--keep", "--merge"];
const STASH_MOVES: &[&str] = &["apply", "branch", "pop", "push", "save"];
const SUBMODULE_MOVES: &[&str] = &["add", "deinit", "update"];
const SPARSE_MOVES: &[&str] = &["add", "disable", "reapply", "set"];
const CARGO_WRITES: &[&str] = &["add", "fix", "fmt", "init", "new", "remove", "rm", "update"];
/// Cargo commands that compile nothing.
const CARGO_IDLE: &[&str] = &["add", "fmt", "init", "metadata", "new", "remove", "rm", "tree", "update"];
const KIT_VERBS: &[&str] = &["land-patch", "move-lines", "restore-tree"];
const SHELLS: &[&str] = &["bash", "powershell", "pwsh", "sh", "zsh"];
const POWERSHELL: &str = "powershell";
const WORD_CHARS: usize = 32;

/// The questions the reading puts to the disk, about local paths only.
pub trait Disk {
    fn is_dir(&self, path: &str) -> bool;
    /// The work tree of the file or folder `path`, "" when none.
    fn root_of(&self, path: &str, env: &Env) -> String;
}

pub struct RealDisk;

impl Disk for RealDisk {
    fn is_dir(&self, path: &str) -> bool {
        kit_base::local_files::is_dir(path)
    }

    fn root_of(&self, path: &str, env: &Env) -> String {
        if self.is_dir(path) { paths::git_root(path, env) } else { paths::git_root_of_file(path, env) }
    }
}

/// The work tree of `path`; `None` for none, and for a path that is not local, which is not looked at.
pub fn root_of(disk: &dyn Disk, path: &str, env: &Env) -> Option<String> {
    if !is_local(path, Style::native()) {
        return None;
    }
    Some(disk.root_of(path, env)).filter(|root| !root.is_empty())
}

/// What one shell line writes.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Rewrites {
    pub trees: Vec<Tree>,
    /// The commands that write them, as `git pull`: never a word of the line but these.
    pub verbs: Vec<String>,
    /// Some command of the line can compile: a build in it would wait for a mark of the same call.
    pub may_build: bool,
    /// Some command of the line is not on the list of those that cannot discard uncommitted work.
    pub discards: bool,
    /// The first command word whose writes cannot be told.
    pub unknown: Option<String>,
}

/// Where the line runs.
pub struct Line<'a> {
    pub command: &'a str,
    pub shell: &'a str,
    pub cwd: &'a str,
    pub kit_root: &'a str,
    pub env: &'a Env,
    pub disk: &'a dyn Disk,
}

impl Line<'_> {
    /// Whether a `cd` into `path` may succeed: a path that is not local is taken as entered and never asked about.
    fn enters(&self, path: &str) -> bool {
        !is_local(path, Style::native()) || self.disk.is_dir(path)
    }
}

impl Rewrites {
    fn add(&mut self, line: &Line, dir: &str, recursive: bool, verb: &str) {
        if !is_local(dir, Style::native()) {
            self.cannot_tell(verb.split(' ').next().unwrap_or(verb));
            return;
        }
        let Some(root) = root_of(line.disk, dir, line.env) else { return };
        match self.trees.iter_mut().find(|tree| tree.root == root) {
            Some(tree) => tree.recursive |= recursive,
            None => self.trees.push(Tree { root, recursive }),
        }
        if !self.verbs.iter().any(|one| one == verb) {
            self.verbs.push(verb.to_string());
        }
    }

    fn cannot_tell(&mut self, word: &str) {
        let word: String = word.chars().filter(|c| c.is_ascii_alphanumeric() || "._->".contains(*c)).take(WORD_CHARS).collect();
        self.unknown.get_or_insert(word);
    }
}

fn has(args: &[String], wanted: &[&str]) -> bool {
    args.iter().any(|arg| wanted.contains(&arg.as_str()))
}

/// The first argument that is no option.
fn first_word(args: &[String]) -> &str {
    args.iter().find(|arg| !arg.starts_with(['-', '+'])).map_or("", String::as_str)
}

/// Whether the git call changes files of its work tree.
fn moves_tree(sub: &str, args: &[String]) -> bool {
    if has(args, &["--help", "-h"]) {
        return false;
    }
    match sub {
        "checkout" | "switch" => !(args.len() == 2 && matches!(args[0].as_str(), "-b" | "-c" | "-B" | "-C")),
        "restore" => !has(args, &["--staged", "-S"]) || has(args, &["--worktree", "-W"]),
        "reset" => has(args, RESET_MOVES),
        "stash" => args.first().is_none_or(|arg| arg.starts_with('-') || STASH_MOVES.contains(&arg.as_str())),
        "submodule" => SUBMODULE_MOVES.contains(&first_word(args)),
        "sparse-checkout" => SPARSE_MOVES.contains(&first_word(args)),
        "apply" => !has(args, APPLY_READS) || has(args, &["--apply"]),
        "clean" | "mv" => !has(args, GIT_DRY) && !args.iter().any(|arg| arg.starts_with('-') && !arg.starts_with("--") && arg.contains('n')),
        "rm" => !has(args, GIT_DRY) && !has(args, &["--cached"]),
        "read-tree" => has(args, &["-u"]),
        _ => GIT_MOVES.contains(&sub),
    }
}

fn resolved(dir: &str, path: &str, env: &Env) -> String {
    jspath::resolve(Style::native(), dir, &[&to_path(path, env)])
}

/// Whether the git call is on the list of those that cannot discard uncommitted work.
fn keeps_work(call: &GitCommand) -> bool {
    let options = || call.args.iter().filter(|arg| arg.starts_with('-'));
    call.options.iter().all(|option| FOLDER_OPTIONS.contains(&option.flag.as_str()))
        && match call.sub.as_str() {
            "pull" | "merge" => options().all(|arg| SAFE_MERGE_OPTIONS.contains(&arg.as_str())),
            "submodule" => {
                first_word(&call.args) == "update"
                    && has(&call.args, &["--init"])
                    && options().all(|arg| SAFE_SUBMODULE_OPTIONS.contains(&arg.as_str()))
            }
            _ => false,
        }
}

fn values<'a>(call: &'a GitCommand, flag: &'a str) -> impl Iterator<Item = &'a str> {
    call.options.iter().filter(move |option| option.flag == flag).map(|option| option.value.as_str())
}

/// The folders a git call's options put in front of its own: every `-C` in order, then the work tree. `None` when they
/// do not surely name it: the shell has yet to expand one (read from `typed`, the words with their backticks), or a git
/// directory is given without its work tree.
fn named_folders<'a>(call: &'a GitCommand, typed: &GitCommand) -> Option<Vec<&'a str>> {
    let expands = |value: &str| value.starts_with('~') || value.contains(['$', '`']);
    let tree = values(call, "--work-tree").last();
    let unexpanded = FOLDER_OPTIONS.iter().any(|flag| values(typed, flag).any(expands));
    if unexpanded || (tree.is_none() && values(call, "--git-dir").next().is_some()) {
        return None;
    }
    Some(values(call, "-C").chain(tree).collect())
}

/// A git call whose command may run in `dirs`; `unsure` when one folder it may run in is not named by the line.
fn git(found: &mut Rewrites, line: &Line, words: &[String], typed: &[String], dirs: &[String], unsure: bool) {
    let call = git_command(words);
    if !moves_tree(&call.sub, &call.args) {
        return;
    }
    let is_full = |folder: &&str| is_absolute(Style::native(), &to_path(folder, line.env));
    let typed = git_command(typed);
    let Some(named) = named_folders(&call, &typed).filter(|named| !unsure || named.iter().any(is_full)) else {
        found.cannot_tell("git");
        return;
    };
    let recursive = call.sub == "submodule" || has(&call.args, &["--recurse-submodules"]);
    found.discards |= !keeps_work(&call);
    // A full path among the named folders replaces whatever the unknown one would have been.
    let here = [line.cwd.to_string()];
    for dir in if unsure { &here[..] } else { dirs } {
        let dir = named.iter().fold(dir.clone(), |dir, folder| resolved(&dir, folder, line.env));
        found.add(line, &dir, recursive, &format!("git {}", call.sub));
    }
}

fn cargo(found: &mut Rewrites, line: &Line, args: &[String], dir: &str) {
    let sub = first_word(args);
    found.may_build |= !CARGO_IDLE.contains(&sub);
    let fixes = sub == "clippy" && has(args, &["--fix"]);
    let only_looks = has(args, &["--help", "-h"]) || (sub == "fmt" && has(args, &["--check"])) || (sub == "update" && has(args, &["--dry-run"]));
    if only_looks || !(fixes || CARGO_WRITES.contains(&sub)) {
        return;
    }
    let inline = args.iter().find_map(|arg| arg.strip_prefix("--manifest-path="));
    let apart = args.iter().position(|arg| arg == "--manifest-path").and_then(|at| args.get(at + 1)).map(String::as_str);
    let at = inline.or(apart).map_or_else(|| dir.to_string(), |manifest| resolved(dir, manifest, line.env));
    found.discards |= !CARGO_SAFE.contains(&sub);
    found.add(line, &at, false, &format!("cargo {sub}"));
}

/// A command that is not git, in `dir` (`None` when the line does not name it).
fn command(found: &mut Rewrites, line: &Line, text: &str, shell: &str, lead: &str, args: &[String], dir: Option<&str>) {
    let is_formatter = match lead {
        "rustfmt" => !has(args, &["--check", "--help", "--print-config", "--version", "-V", "-h"]) && !has(args, &["stdout"]),
        "taplo" => matches!(first_word(args), "fmt" | "format") && !has(args, &["--check"]),
        _ => false,
    };
    // A formatter that only looks writes nothing; that is known too.
    if matches!(lead, "rustfmt" | "taplo") && !is_formatter {
        return;
    }
    if lead == "cargo" || is_formatter || KIT_VERBS.contains(&lead) {
        let Some(dir) = dir else {
            found.may_build = true;
            found.cannot_tell(lead);
            return;
        };
        if lead == "cargo" {
            cargo(found, line, args, dir);
        } else if is_formatter {
            let file = args.iter().find(|arg| !arg.starts_with('-') && (arg.ends_with(".rs") || arg.ends_with(".toml")));
            let at = file.map_or_else(|| dir.to_string(), |file| resolved(dir, file, line.env));
            found.add(line, &at, false, lead);
        } else {
            found.discards = true;
            found.add(line, dir, false, lead);
        }
        return;
    }
    let home = line.env.home_dir();
    let place = Place { dir: dir.unwrap_or(line.cwd), kit_root: line.kit_root, home: &home };
    let (kind, word) = kind_of(text, shell == POWERSHELL, place);
    found.may_build |= kind != Kind::Reader;
    // A shell's own script is read command by command.
    if matches!(kind, Kind::Rewriter | Kind::Unlisted) && !SHELLS.contains(&lead) {
        found.cannot_tell(&word);
    }
}

/// What stands deeper than is read: each word that names a command this reading knows counts as a call of it, and the
/// writes of the rest cannot be told.
fn unread(found: &mut Rewrites, line: &Line, deeper: &Deeper, dirs: &[String], unsure: bool) {
    let is_known = |name: &str| matches!(name, "git" | "cargo" | "rustfmt" | "taplo") || KIT_VERBS.contains(&name);
    for call in deeper.commands(&is_known) {
        match call[0].as_str() {
            "git" => git(found, line, &call[1..], &call[1..], dirs, unsure),
            lead => command(found, line, "", line.shell, lead, &call[1..], dirs.first().filter(|_| !unsure).map(String::as_str)),
        }
    }
    if let Some(word) = deeper.words().first() {
        found.may_build = true;
        found.cannot_tell(word);
    }
}

/// `inherited`: the folder the text starts in is not surely `cwd`.
fn walk(found: &mut Rewrites, line: &Line, text: &str, shell: &str, cwd: &str, depth: usize, inherited: bool) {
    let read = segments(text, shell);
    let parts = if read.ambiguous() { blind_segments(text) } else { read.parts };
    let folders = folders_per_segment(text, &parts, cwd, shell, line.env, &|path| line.enters(path));
    for (segment, folders) in parts.iter().zip(folders) {
        let unsure = inherited || folders.iter().any(Option::is_none);
        let dir = folders.first().and_then(Option::as_ref).filter(|_| !unsure).cloned();
        // Of the folders the command may run in, the ones that are there when any is.
        let mut dirs: Vec<String> = folders.into_iter().flatten().collect();
        let is_there = |dir: &String| is_local(dir, Style::native()) && line.disk.is_dir(dir);
        if dirs.iter().any(is_there) {
            dirs.retain(is_there);
        }
        let mut typed = command_tokens(&segment.text);
        typed.retain(|word| !cleaned(std::slice::from_ref(word)).is_empty());
        let words: Vec<String> = cleaned(&typed).iter().map(|word| dequoted(word)).collect();
        let mut lead = String::new();
        let at = lead_index(&words, |name, _| {
            lead = name.to_lowercase();
            true
        }, &WalkOptions::default());
        if let Some(at) = at {
            let lead = lead.strip_suffix(".exe").unwrap_or(&lead);
            if lead == "git" {
                git(found, line, &words[at + 1..], &typed[at + 1..], &dirs, unsure);
            } else {
                command(found, line, &segment.text, shell, lead, &words[at + 1..], dir.as_deref());
            }
        }
        if dirs.is_empty() {
            dirs.push(cwd.to_string());
        }
        let inner = inner_runs(&segment.text, shell, depth);
        unread(found, line, &inner.deeper, &dirs, unsure);
        for run in inner.runs {
            for start in &dirs {
                walk(found, line, &run.text, run.shell, start, depth + 1, unsure);
            }
        }
    }
}

pub fn read(line: &Line) -> Rewrites {
    let mut found = Rewrites::default();
    walk(&mut found, line, line.command, line.shell, line.cwd, 0, false);
    found
}
