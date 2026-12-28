//! PreToolUse (Bash|PowerShell): every agent stays on main in the one checkout (hooks/branch-guard.mjs, KIT-D039).
//!
//! A command that does not hold `git` and one of the words that move a branch leaves before any file access. Branches,
//! remotes and roots are read from the repo's files.

use std::path::Path;
use std::sync::LazyLock;

use hook_core::{Answer, Budget, Call, Check, Verdict};
use hook_file_rules::branch_ops::{classify_git_segment, tokenize, Lookups, Verdict as Git};
use hook_file_rules::git_refs::{files_answer, git_dirs};
use kit_base::exec::git;
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::paths::{adopted, git_root};
use kit_shell::folder_moves::{enters_directory, folders_per_segment, git_folders};
use kit_shell::git_subcommand::git_command;
use kit_shell::shell_segments::{segments, shell_of_tool, to_path, AMBIGUOUS_MESSAGE};
use kit_store::block_triage::triage_footer;
use regex::Regex;
use tree_changes::{call_only_reads, read_note};

/// What a reading command gets in place of the refusal over its quoting (KIT-D239).
const UNQUOTED_NOTE: &str = "Ran as asked. Next time single-quote the text: this quoting cannot be judged in a command that writes.";

pub const CHECK: &dyn Check = &BranchGuard;

pub struct BranchGuard;

const MOVES: [&str; 5] = ["switch", "checkout", "branch", "worktree", "clone"];
/// Sibling folders asked for their remotes.
const SIBLINGS_MAX: usize = 500;

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static GIT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u:\bgit\b)"));
static MOVE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u:\b(?:switch|checkout|branch|worktree|clone)\b)"));
static ESCAPE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\[maintainer-asked-branch:\s*[^\]\s][^\]]*\]"));
/// A git invocation, not git quoted inside another command.
static INVOCATION: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?s)^(?:[A-Za-z_][A-Za-z0-9_]*=\S*\s+)*git(?:\.exe)?\s+(.+)"));
static URL: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^[a-z][a-z0-9+.-]*://"));
static SCP: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[^/\\]+@[^:]+:"));
static DRIVE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z]:[\\/]"));
static SCHEME: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[a-z][a-z0-9+.-]*://"));
static USER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[^@/]+@"));

fn may_move(command: &str) -> bool {
    command.contains("git") && MOVES.iter().any(|word| command.contains(word)) && GIT.is_match(command) && MOVE.is_match(command)
}

fn is_url(source: &str) -> bool {
    URL.is_match(source) || (SCP.is_match(source) && !DRIVE.is_match(source))
}

/// host/owner/repo, so https, ssh and scp spellings of one remote compare equal.
fn remote_key(source: &str) -> String {
    let lower = source.trim().to_lowercase();
    let bare = SCHEME.replace(&lower, "");
    let bare = USER.replace(&bare, "");
    // `host:owner` is scp's spelling; `host:22` is a port.
    let bare = match bare.split_once(':') {
        Some((host, rest)) if !host.is_empty() && !host.contains('/') && !rest.starts_with(|c: char| c.is_ascii_digit()) => format!("{host}/{rest}"),
        _ => bare.into_owned(),
    };
    let bare = bare.replace('\\', "/");
    let bare = bare.trim_end_matches('/');
    bare.strip_suffix(".git").unwrap_or(bare).to_string()
}

fn resolve(base: &str, target: &str) -> String {
    jspath::resolve(Style::native(), base, &[target])
}

fn parent(path: &str) -> String {
    jspath::dirname(Style::native(), path)
}

/// False for a network path, which is never opened.
fn on_this_machine(path: &str) -> bool {
    is_local(path, Style::native())
}

struct Judge<'a> {
    call: &'a Call,
}

impl Judge<'_> {
    fn adopted_root(&self, dir: &str) -> String {
        if !on_this_machine(dir) {
            return String::new();
        }
        let root = git_root(dir, &self.call.env);
        if adopted(&root) { root } else { String::new() }
    }

    /// The adopted sibling in `folder` that has `source` as a remote.
    fn sibling_copy_of(&self, folder: &str, source: &str) -> Option<String> {
        if !on_this_machine(folder) {
            return None;
        }
        let key = remote_key(source);
        std::fs::read_dir(folder).ok()?.flatten().take(SIBLINGS_MAX).find_map(|entry| {
            let dir = jspath::join(Style::native(), &[folder, &entry.file_name().to_string_lossy()]);
            let dirs = git_dirs(&dir).filter(|_| adopted(&dir))?;
            dirs.remote_urls().iter().any(|url| remote_key(url) == key).then_some(dir)
        })
    }

    /// Why a clone makes a second copy of a project.
    fn clone_reason(&self, source: &str, dest: &str, cwd: &str) -> Option<String> {
        let env = &self.call.env;
        let local = if is_url(source) { String::new() } else { resolve(cwd, &to_path(source, env)) };
        let named = if dest.is_empty() {
            let base = jspath::basename(Style::native(), &to_path(source, env)).to_string();
            let cut = base.len().saturating_sub(".git".len());
            if base.to_ascii_lowercase().ends_with(".git") { base[..cut].to_string() } else { base }
        } else {
            dest.to_string()
        };
        let target = resolve(cwd, &to_path(&named, env));
        let mut above = parent(&target);
        while on_this_machine(&above) && !Path::new(&above).exists() && parent(&above) != above {
            above = parent(&above);
        }
        let inside = self.adopted_root(&above);
        if !inside.is_empty() {
            return Some(format!("clones into project {inside}"));
        }
        if on_this_machine(&local) && Path::new(&local).exists() {
            let of = self.adopted_root(&local);
            if !of.is_empty() {
                return Some(format!("copies project {of}"));
            }
        }
        if !is_url(source) && !jspath::is_absolute(Style::native(), &to_path(source, env)) {
            return None;
        }
        self.sibling_copy_of(&parent(&target), source).map(|sibling| format!("duplicates {sibling} (same remote) beside it"))
    }

    fn classify(&self, toks: &[String], root: &str) -> Git {
        let env = &self.call.env;
        // The files answer unless the environment points git elsewhere or the refs are no files.
        let dirs = git_dirs(root).filter(|d| files_answer(env) && !d.refs_need_git());
        let ask = |args: &[&str]| {
            if root.is_empty() {
                return String::new();
            }
            let mut all = vec!["-C", root];
            all.extend_from_slice(args);
            git(&all, &self.call.cwd, env).trim().to_string()
        };
        let symbolic = || match &dirs {
            Some(dirs) => dirs.symbolic("refs/remotes/origin/HEAD"),
            None => ask(&["symbolic-ref", "refs/remotes/origin/HEAD"]),
        };
        let is_branch = |name: &str| match &dirs {
            Some(dirs) => dirs.has_ref(&format!("refs/heads/{name}")),
            None => !ask(&["rev-parse", "--verify", "--quiet", &format!("refs/heads/{name}")]).is_empty(),
        };
        let is_remote_only = |name: &str| !is_branch(name) && dirs.as_ref().is_some_and(|d| d.remote_has(name));
        let is_default = |name: &str| name == "main" || name == "master" || symbolic().strip_prefix("refs/remotes/origin/") == Some(name);
        classify_git_segment(toks, &Lookups { is_branch: &is_branch, is_remote_only: &is_remote_only, is_default: &is_default })
    }

    /// The operation that would make a second branch or checkout.
    fn second_checkout(&self, command: &str, shell: &str) -> Option<String> {
        let env = &self.call.env;
        let parts = segments(command, shell).parts;
        let folders = folders_per_segment(command, &parts, &self.call.cwd, shell, env, &enters_directory);
        for (segment, folders) in parts.iter().zip(folders) {
            let mut segment = segment.text.trim();
            if !segment.contains('(') {
                segment = segment.trim_end_matches(')').trim_end();
            }
            let Some(invocation) = INVOCATION.captures(segment) else { continue };
            let toks = tokenize(&invocation[1], shell);
            for cwd in git_folders(folders) {
                let dir = git_command(&toks)
                    .options
                    .iter()
                    .filter(|option| option.flag == "-C")
                    .fold(cwd, |dir, option| resolve(&dir, &to_path(&option.value, env)));
                let root = git_root(&dir, env);
                match self.classify(&toks, &root) {
                    Git::Flip(op) if adopted(&root) => return Some(op),
                    Git::Clone { src, dest } => {
                        if let Some(why) = self.clone_reason(&src, &dest, &dir) {
                            return Some(format!("{segment}   ({why})"));
                        }
                    }
                    Git::Flip(_) | Git::Allowed => {}
                }
            }
        }
        None
    }
}

fn block_message(op: &str, transcript: &str) -> String {
    [
        "",
        "BLOCKED: a second branch or checkout (KIT-D039, KIT-T082).",
        &format!("  {op}"),
        "",
        "Every agent works in the ONE checkout, on main, one at a time, keeping it building by",
        "testing each step. No worktrees, clones, feature branches or second work directories:",
        "separate copies duplicate effort and strand work (2026-09-28: half-done work moved into",
        "a second directory, then force-deleted). Commit to main and push instead.",
        "",
        "Only if the maintainer explicitly asked for this, quote him in the command:",
        "  [maintainer-asked-branch: <his words>]",
        &triage_footer(transcript),
    ]
    .join("\n")
}

impl Check for BranchGuard {
    fn name(&self) -> &'static str {
        "branch-guard"
    }

    fn check_id(&self) -> &'static str {
        "second-checkout"
    }

    fn budget(&self) -> Budget {
        Budget::ORDINARY
    }

    fn run(&self, call: &Call) -> Verdict {
        let command = call.payload.command();
        if !may_move(command) || ESCAPE.is_match(command) {
            return Ok(Answer::pass());
        }
        let shell = shell_of_tool(call.payload.tool_name());
        if segments(command, shell).ambiguous() {
            let here = call.root();
            if call_only_reads(call) {
                return Ok(read_note(call, &here, self.check_id(), UNQUOTED_NOTE));
            }
            return Ok(if here.is_empty() || adopted(&here) {
                Answer::refuse(format!(
                    "\nBLOCKED: a git command that may switch, branch or clone cannot be judged (KIT-D039). {AMBIGUOUS_MESSAGE}\n{}",
                    triage_footer(&call.transcript())
                ))
            } else {
                Answer::pass()
            });
        }
        Ok(match (Judge { call }).second_checkout(command, shell) {
            Some(op) => Answer::refuse(block_message(&op, &call.transcript())),
            None => Answer::pass(),
        })
    }
}
