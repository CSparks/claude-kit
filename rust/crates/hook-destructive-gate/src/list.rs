//! The list: every command this gate refuses, and no other. An entry belongs only if neither git nor a later check can
//! undo the loss.

use kit_base::jspath::Style;
use kit_base::local_files::is_dir;
use kit_base::local_path::{is_local, leads_away};
use kit_base::Env;
use kit_shell::deeper_commands::{self, Named};
use kit_shell::git_subcommand::{git_command, GitCommand};
use kit_shell::shell_segments::shell_of_tool;

use crate::command::{commands, expands, path_in, Command};

/// `cmd /c` inside `cmd /c` read this deep.
const CMD_NESTING: usize = 3;

/// What a listed command puts at risk; `loss` measures it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Risk {
    /// Every uncommitted change of the repo.
    AllChanges,
    /// The changes a `checkout` of these arguments overwrites; `paths` is what follows `--`, when there is one.
    Checkout { args: Vec<String>, paths: Option<Vec<String>> },
    /// The changes under `paths`; with `staged` the staged ones too.
    Paths { paths: Vec<String>, staged: bool },
    /// The files a `clean` with these dry-run arguments lists.
    Untracked(Vec<String>),
    Stash,
    Remote,
    /// Folders a recursive delete names, absolute; `contents` for a `folder/*`, which spares hidden names.
    Folders(Vec<Folder>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub path: String,
    pub contents: bool,
}

pub struct Entry {
    pub name: &'static str,
    pub safe: &'static str,
    risk: fn(&Command, &Env) -> Option<Risk>,
}

pub const LIST: &[Entry] = &[
    Entry {
        name: "git reset --hard",
        safe: "commit the changes first, or `git stash push -m <why>`; `git reset --keep <commit>` moves the branch and keeps them.",
        risk: reset_hard,
    },
    Entry {
        name: "git clean -f",
        safe: "read `git clean -n` first and delete the named files you wrote one by one, or `git stash push -u -- <paths>`.",
        risk: clean,
    },
    Entry {
        name: "git checkout over uncommitted files",
        safe: "`git stash push -u -m <why> -- <each file of yours>` puts the changes and the new files aside in one step, with no delete to send, and `git stash pop` brings them back; `git show HEAD:<path>` reads the committed text.",
        risk: checkout,
    },
    Entry {
        name: "git restore over uncommitted files",
        safe: "`git stash push -u -m <why> -- <each file of yours>` puts the changes and the new files aside in one step, with no delete to send, and `git stash pop` brings them back; `git restore --staged <paths>` only unstages.",
        risk: restore,
    },
    Entry {
        name: "git stash drop/clear",
        safe: "leave the stash in place, or keep its content on a ref first: `git stash branch <name> stash@{n}`.",
        risk: stash,
    },
    Entry {
        name: "a forced push",
        safe: "`git pull --rebase` and push normally, or push the commits to a new branch name.",
        risk: push,
    },
    Entry {
        name: "a recursive delete",
        safe: "commit or stash what is in the folder first (`git stash push -u -- <folder>`), or delete the files you wrote one by one.",
        risk: recursive_delete,
    },
];

/// What the list is about, by its words alone.
const WORDS: &[Named] = &[
    ("git", &["reset", "clean", "checkout", "restore", "stash", "push"]),
    ("rm", &[]),
    ("rmdir", &[]),
    ("rd", &[]),
    ("del", &[]),
    ("erase", &[]),
    ("remove-item", &[]),
    ("ri", &[]),
];

/// Why one of them may stand in the line where commands are not read.
pub fn hidden(command: &str, tool: &str) -> Option<&'static str> {
    deeper_commands::hidden(command, shell_of_tool(tool), WORDS)
}

/// One command of a line that is on the list.
pub struct Found {
    pub entry: &'static Entry,
    pub risk: Risk,
    pub dir: Option<String>,
}

/// The commands of the list that a line holds, read from its text: no file is touched and every `cd` is taken to succeed.
pub fn listed_by_text(command: &str, tool: &str, cwd: &str, env: &Env) -> Vec<Found> {
    found_in(commands(command, tool, cwd, env, &|_| true), env)
}

/// The same, once for each folder the shell may be in. The disk is asked about a `cd` only in a line that holds one.
pub fn listed(command: &str, tool: &str, cwd: &str, env: &Env) -> Vec<Found> {
    let found = listed_by_text(command, tool, cwd, env);
    if found.is_empty() {
        return found;
    }
    found_in(commands(command, tool, cwd, env, &|dir| !is_local(dir, Style::native()) || leads_away(dir) || is_dir(dir)), env)
}

fn found_in(commands: Vec<Command>, env: &Env) -> Vec<Found> {
    commands
        .into_iter()
        .filter_map(|mut command| {
            if command.name == "git" {
                command.dir = git_dir(&command, env);
            }
            LIST.iter()
                .find_map(|entry| (entry.risk)(&command, env).map(|risk| Found { entry, risk, dir: command.dir.clone() }))
        })
        .collect()
}

fn git(command: &Command) -> Option<GitCommand> {
    if command.name != "git" {
        return None;
    }
    let raw: Vec<&str> = command.args.iter().map(|a| a.value.as_str()).collect();
    Some(git_command(&raw))
}

/// The folder a git command acts in, its `-C` applied.
fn git_dir(command: &Command, env: &Env) -> Option<String> {
    let dir = git(command)?.dir;
    if dir.is_empty() {
        return command.dir.clone();
    }
    if expands(&dir) {
        return None;
    }
    path_in(command.dir.as_deref(), &dir, env)
}

/// True when a short-flag word such as `-fd` holds `letter`.
fn short(word: &str, letter: char) -> bool {
    word.len() > 1 && word.starts_with('-') && !word.starts_with("--") && word.contains(letter)
}

fn has(args: &[String], long: &str, letter: Option<char>) -> bool {
    args.iter().take_while(|a| *a != "--").any(|a| a == long || letter.is_some_and(|l| short(a, l)))
}

fn reset_hard(command: &Command, _: &Env) -> Option<Risk> {
    let git = git(command)?;
    (git.sub == "reset" && has(&git.args, "--hard", None)).then_some(Risk::AllChanges)
}

fn clean(command: &Command, _: &Env) -> Option<Risk> {
    let git = git(command)?;
    if git.sub != "clean" || git.args.iter().any(|a| expands(a)) {
        return None;
    }
    let mut dry = vec!["-n".to_string()];
    let mut paths = vec!["--".to_string()];
    let mut args = git.args.iter();
    let (mut literal, mut force) = (false, false);
    let exclude = |pattern: &str| format!("--exclude={pattern}");
    while let Some(arg) = args.next() {
        if literal || !arg.starts_with('-') {
            paths.push(arg.clone());
            continue;
        }
        match arg.as_str() {
            "--" => literal = true,
            "--dry-run" | "--interactive" => return None,
            // A second force takes nested checkouts too, so the dry run gets each one.
            "--force" => {
                force = true;
                dry.push("-f".to_string());
            }
            "--exclude" => dry.extend(args.next().map(|pattern| exclude(pattern))),
            long if long.starts_with("--exclude=") => dry.push(arg.clone()),
            long if long.starts_with("--") => {}
            // What follows an `e` in the cluster is its pattern, else the next word is.
            cluster => {
                let (flags, pattern) = cluster.split_once('e').map_or((cluster, None), |(flags, pattern)| (flags, Some(pattern)));
                if flags.contains(['n', 'i']) {
                    return None;
                }
                force |= flags.contains('f');
                let kept: String = flags.chars().filter(|c| "fdxX".contains(*c)).collect();
                if !kept.is_empty() {
                    dry.push(format!("-{kept}"));
                }
                dry.extend(match pattern {
                    Some("") => args.next().map(|pattern| exclude(pattern)),
                    joined => joined.map(exclude),
                });
            }
        }
    }
    dry.extend(paths);
    force.then_some(Risk::Untracked(dry))
}

fn checkout(command: &Command, _: &Env) -> Option<Risk> {
    let git = git(command)?;
    // `-p` asks about each hunk; `--ours` and `--theirs` settle a conflict.
    let asks = ["--patch", "--ours", "--theirs"].iter().any(|f| has(&git.args, f, None)) || has(&git.args, "--patch", Some('p'));
    if git.sub != "checkout" || asks || git.args.iter().any(|a| expands(a)) {
        return None;
    }
    if has(&git.args, "--force", Some('f')) {
        return Some(Risk::AllChanges);
    }
    let split = git.args.iter().position(|a| a == "--");
    let paths = split.map(|at| git.args[at + 1..].to_vec());
    let before = &git.args[..split.unwrap_or(git.args.len())];
    if ["-b", "-B", "--orphan"].iter().any(|f| before.iter().any(|a| a == f)) {
        return None;
    }
    let args: Vec<String> = before.iter().filter(|a| !a.starts_with('-')).cloned().collect();
    (!args.is_empty() || paths.is_some()).then_some(Risk::Checkout { args, paths })
}

fn restore(command: &Command, _: &Env) -> Option<Risk> {
    let git = git(command)?;
    if git.sub != "restore" || has(&git.args, "--patch", Some('p')) || git.args.iter().any(|a| expands(a)) {
        return None;
    }
    let staged = has(&git.args, "--staged", Some('S'));
    let worktree = has(&git.args, "--worktree", Some('W'));
    if staged && !worktree {
        return None;
    }
    let mut paths = Vec::new();
    let mut source = false;
    let mut args = git.args.iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            paths.extend(args.by_ref().cloned());
        } else if arg == "--source" || arg == "-s" {
            source = args.next().is_some();
        } else if arg.starts_with('-') {
            source |= arg.starts_with("--source=") || arg.starts_with("-s");
        } else {
            paths.push(arg.clone());
        }
    }
    (!paths.is_empty()).then_some(Risk::Paths { paths, staged: staged || source })
}

fn stash(command: &Command, _: &Env) -> Option<Risk> {
    let git = git(command)?;
    let verb = git.args.first().map(String::as_str);
    (git.sub == "stash" && matches!(verb, Some("drop" | "clear"))).then_some(Risk::Stash)
}

fn push(command: &Command, _: &Env) -> Option<Risk> {
    let git = git(command)?;
    if git.sub != "push" || has(&git.args, "--dry-run", Some('n')) {
        return None;
    }
    let forced = has(&git.args, "--force", Some('f'))
        || git.args.iter().any(|a| a == "--mirror" || a.starts_with("--force-with-lease") || a.starts_with('+'));
    forced.then_some(Risk::Remote)
}

fn recursive(command: &Command) -> bool {
    let cmd_switch = matches!(command.name.as_str(), "rmdir" | "rd" | "del" | "erase");
    command.args.iter().take_while(|a| a.value != "--").any(|a| {
        let word = a.value.as_str();
        if cmd_switch && (word.eq_ignore_ascii_case("/s") || word.eq_ignore_ascii_case("//s")) {
            return true;
        }
        if command.powershell {
            let flag = word.split(':').next().unwrap_or("").to_ascii_lowercase();
            return flag.len() > 1 && "-recurse".starts_with(&flag);
        }
        command.name == "rm" && (word == "--recursive" || short(word, 'r') || short(word, 'R'))
    })
}

/// `cmd /c "rmdir /s /q x"` as the command it hands to cmd.
fn inside_cmd(command: &Command) -> Option<Command> {
    let at = command.args.iter().position(|a| a.value.eq_ignore_ascii_case("/c") || a.value.eq_ignore_ascii_case("//c"))?;
    let mut tokens = Vec::new();
    for arg in &command.args[at + 1..] {
        for part in arg.literal.split_whitespace() {
            let text = part.trim_matches(['"', '\'']).to_string();
            let mut token = arg.clone();
            (token.raw, token.value, token.literal) = (text.clone(), text.clone(), text);
            tokens.push(token);
        }
    }
    let name = tokens.first()?.value.to_ascii_lowercase();
    Some(Command { name, args: tokens.split_off(1), dir: command.dir.clone(), powershell: false })
}

fn recursive_delete(command: &Command, env: &Env) -> Option<Risk> {
    let mut inner = None;
    for _ in 0..CMD_NESTING {
        let outer = inner.as_ref().unwrap_or(command);
        if outer.name != "cmd" {
            break;
        }
        inner = Some(inside_cmd(outer)?);
    }
    let command = inner.as_ref().unwrap_or(command);
    if !matches!(command.name.as_str(), "rm" | "rmdir" | "rd" | "del" | "erase" | "remove-item" | "ri") || !recursive(command) {
        return None;
    }
    let mut folders = Vec::new();
    for arg in &command.args {
        let word = arg.value.as_str();
        if word.starts_with('-') || word.eq_ignore_ascii_case("/s") || word.eq_ignore_ascii_case("/q") || expands(&arg.raw) {
            continue;
        }
        // `literal` keeps the backslashes of a Windows path that bash would drop.
        let parts: Vec<&str> =
            if command.powershell { arg.literal.split(',').filter(|p| !p.is_empty()).collect() } else { vec![&arg.literal] };
        for part in parts {
            // PowerShell's `*` matches dot names, and with `-Force` hidden ones, so there it stands for the folder itself.
            let (path, contents) = match part.strip_suffix('*') {
                Some(head) if head.is_empty() || head.ends_with(['/', '\\']) => (if head.is_empty() { "." } else { head }, !command.powershell),
                _ => (part, false),
            };
            folders.extend(path_in(command.dir.as_deref(), path, env).map(|path| Folder { path, contents }));
        }
    }
    (!folders.is_empty()).then_some(Risk::Folders(folders))
}
