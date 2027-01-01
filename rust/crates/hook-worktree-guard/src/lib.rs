//! PreToolUse (Bash|PowerShell): `git stash` in a linked work tree is refused, and a mutating git command whose
//! directory is an agent's work tree by drift is warned of (hooks/worktree-guard.mjs, KIT-T233, KIT-T115).
//!
//! Only a command naming `stash`, or one run inside `.claude/worktrees/`, is read further. No git starts.

use std::sync::LazyLock;

use hook_core::{Answer, Budget, Call, Check, Verdict};
use hook_file_rules::git_refs::git_dirs;
use kit_base::jspath::{self, Style};
use kit_base::paths::{adopted, git_root};
use kit_shell::deeper_commands::{may_act_elsewhere, unsplit};
use kit_shell::hits::git_calls::{git_calls, GitCall};
use kit_shell::shell_segments::shell_of_tool;
use kit_store::exclusions::{exclude_footer, path_excluded};
use regex::Regex;

pub const CHECK: &dyn Check = &WorktreeGuard;

pub struct WorktreeGuard;

/// What the refusal advises. The destructive gate and the commit gate let it through; their tests hold this text.
const WIP_COMMIT: &str = "git commit -am \"wip: baseline [no-log: baseline]\"";
const MUTATING: [&str; 10] = ["commit", "merge", "push", "rebase", "reset", "checkout", "switch", "cherry-pick", "am", "revert"];

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static WORKTREE_DIR: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)(^|/)\.claude/worktrees/"));
static ALLOW: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\[allow-stash\b"));

fn in_agent_tree(dir: &str) -> bool {
    WORKTREE_DIR.is_match(&format!("{}/", dir.replace('\\', "/")))
}

/// The main checkout of the repo `root` is a work tree of, "" when its git folder names none.
fn main_root(root: &str) -> String {
    git_dirs(root).map_or_else(String::new, |dirs| jspath::slashed(&jspath::dirname(Style::native(), &dirs.common)))
}

fn stash_refusal(command: &str, transcript: &str) -> String {
    [
        "",
        "BLOCKED: git stash inside a git worktree (KIT-T233).",
        &format!("  {}", command.trim()),
        "",
        "refs/stash lives in the COMMON git dir, so every worktree shares ONE stash stack.",
        "A parallel agent's pop/drop can apply or destroy YOUR entry (and a long-lived stash",
        "on the main checkout can be popped into a worktree). Use a private baseline instead:",
        "  git show HEAD:<path>                                      # the text before your change",
        &format!("  {WIP_COMMIT}   # then `git reset --soft HEAD~1` takes it back up"),
        "",
        "Deliberate, logged escape: include [allow-stash: <reason>] in the command, or set",
        "CLAUDE_KIT_ALLOW_STASH=1.",
    ]
    .join("\n")
        + &exclude_footer("worktree-stash", transcript)
}

fn drift_warning(calls: &[GitCall], cwd: &str, transcript: &str) -> Option<String> {
    let mut mutating: Vec<&str> = Vec::new();
    for call in calls.iter().filter(|call| MUTATING.contains(&call.sub.as_str())) {
        if !mutating.contains(&call.sub.as_str()) {
            mutating.push(&call.sub);
        }
    }
    (!mutating.is_empty()).then(|| {
        [
            "",
            &format!("WARNING: mutating git command ({}) in an agent worktree (KIT-T115).", mutating.join(", ")),
            &format!("  cwd: {cwd}"),
            "",
            "This shell is inside .claude/worktrees/ — the commit/merge lands on the AGENT branch,",
            "not the repo you probably meant. `cd` to the repo root first, or name the target:",
            "  git -C <repo-root> <command>",
            "",
            "If the worktree IS the target, pass it explicitly (git -C <worktree> …) to silence this.",
        ]
        .join("\n")
            + &exclude_footer("worktree-cwd", transcript)
    })
}

impl Check for WorktreeGuard {
    fn name(&self) -> &'static str {
        "worktree-guard"
    }

    fn check_id(&self) -> &'static str {
        "worktree-safety"
    }

    fn budget(&self) -> Budget {
        Budget::ORDINARY
    }

    fn run(&self, call: &Call) -> Verdict {
        let command = call.payload.command();
        let drifted = in_agent_tree(&call.cwd);
        let may_stash = |text: &str| text.contains("git") && text.contains("stash");
        if !(drifted && command.contains("git") || may_stash(command) || may_stash(&unsplit(command))) {
            return Ok(Answer::pass());
        }
        let env = &call.env;
        let allowed = ALLOW.is_match(command)
            || env.non_empty("CLAUDE_KIT_ALLOW_STASH").is_some_and(|v| ["1", "true", "yes"].iter().any(|yes| v.eq_ignore_ascii_case(yes)));
        let mut calls = git_calls(command, shell_of_tool(call.payload.tool_name()), &call.cwd, env);
        // A stash deeper than is read, in a line that names another folder, may be of any work tree.
        if !allowed && calls.deeper.names(&[("git", &["stash"])]) && may_act_elsewhere(command) {
            return Ok(Answer::refuse(stash_refusal(command, &call.transcript())));
        }
        calls.calls.retain(|git| !git.sub.is_empty());
        let named = calls.calls.iter().find(|git| git.explicit_dir).map(|git| git.dir.clone());
        let dir = named.clone().unwrap_or_else(|| call.cwd.clone());
        // Adoption belongs to the repo: a linked work tree may carry no .ai/ on its branch.
        let root = git_root(&dir, env);
        let main = main_root(&root);
        if !adopted(&root) && !adopted(&main) {
            return Ok(Answer::pass());
        }
        let excluded = |check: &str| path_excluded(&root, check, &dir) || (!main.is_empty() && path_excluded(&main, check, &dir));
        // A git folder that may not be read is a folder elsewhere, as a linked work tree's is.
        let linked = || in_agent_tree(&dir) || git_dirs(&root).is_none_or(|dirs| dirs.is_linked_worktree());
        if !allowed && !excluded("worktree-stash") && calls.may_run("stash") && linked() {
            return Ok(Answer::refuse(stash_refusal(command, &call.transcript())));
        }
        // Only an implicit directory can be an accident; a named one was chosen.
        let warning = (named.is_none() && drifted && !excluded("worktree-cwd")).then(|| drift_warning(&calls.calls, &call.cwd, &call.transcript())).flatten();
        Ok(Answer::pass().warn(&warning.unwrap_or_default()))
    }
}
