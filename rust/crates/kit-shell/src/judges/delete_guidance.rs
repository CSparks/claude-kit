//! What the source-shell gate tells a caller whose shell delete of a source file was refused
//! (hooks/lib/delete-guidance.mjs): the rule, then the one way out that fits why.

use kit_base::jspath::{resolve, Style};
use kit_store::agent_gate_guide::BASELINE_ROUTE;

use super::owns_untracked_file::refusal as r;

pub const DELETE_RULE: &str = "a shell delete (rm, del, Remove-Item) of source, or a git call that deletes or hides files (git clean, git rm -f, git stash -u), passes only for a file this caller wrote with Write or Edit and has not changed since, one named file per operand, whose name the command spells out or assigns to a variable as one literal; a tracked file is removed with `git rm -- <path>`; a git stash naming files passes only for this caller's own files, for the main thread too; a git call that may take files it does not name (no path, a directory, a glob) passes only while no other writer is live in the checkout; a file another session or agent wrote, or no tool wrote, is left to the main thread: a subagent raises it there, and the main thread removes an untracked one with the plain `rm <path>` (PowerShell: `Remove-Item <path>`) once no live writer holds it, no git discard verb";

pub const RELEASE_HINT: &str = "If that writer is dead (killed by an API error: no stop event), release its claims with `claims --release <agent id> --reason \"<why>\"` (refused for an agent that wrote in the last 5 minutes).";
const RESTORE_FORM: &str = "`git restore -- <path> <path> ...`, naming each tracked file (no directory, no glob, no `.`)";
pub const RESTORE_TREE_FORM: &str = "`restore-tree <rev> <dir> ...` puts directories as <rev> had them and removes the files <rev> lacks; `restore-tree --back <dir> ...` returns them to HEAD";

/// What the gate knows about the refused call; an unknown text is empty.
#[derive(Clone, Copy, Debug, Default)]
pub struct Refused<'a> {
    pub path: &'a str,
    pub cwd: &'a str,
    /// The unresolved delete operand.
    pub operand: &'a str,
    /// The git call that was refused.
    pub verb: &'a str,
    /// The part of the git call that names no file.
    pub what: &'a str,
    pub main_thread: bool,
    /// The live writers named for a live-writer refusal.
    pub holders: &'a [String],
}

/// A git call that integrates or reconfigures: `git pull`, `rebase`, `stash`, `merge`, or exactly `git config`.
fn is_integration(verb: &str) -> bool {
    let Some(rest) = verb.strip_prefix("git ") else { return false };
    ["pull", "rebase", "stash", "merge"].iter().any(|word| rest.starts_with(word)) || rest == "config"
}

const CONFIG_WAY_OUT: &str = "This git config call is not exactly a read (an optional scope flag --global, --local, --system or --worktree, an optional --show-origin and --show-scope, then exactly one of --get <key>, --get-all <key>, --get-regexp <pattern>, --list, -l, get <key>, list; anything else, an abbreviated option or a bare key included, is refused), and another writer is live in this checkout: git configuration is shared by every writer, and keys such as pull.rebase, merge.autoStash, rebase.autoStash, branch.<name>.rebase and include.path change what every later pull, rebase or merge does to their uncommitted work. An agent has no need to change it here: raise it to the coordinator, who runs the same call once no other writer is live in this checkout (a pre-push wiring such as core.hooksPath at a quiet moment, before a push agent is dispatched).";

fn baseline_route(verb: &str) -> String {
    if !verb.starts_with("git stash") {
        return String::new();
    }
    format!("\n  {}", BASELINE_ROUTE.join("\n  "))
}

fn integration_way_out(verb: &str) -> String {
    if verb == "git config" {
        return CONFIG_WAY_OUT.to_string();
    }
    let who = if verb.contains("--autostash") {
        " (an autostash is refused whether or not another writer is live)"
    } else {
        ", and another writer is live in it"
    };
    format!(
        "{verb} here would stash, rebase or move the tracked changes of every writer of this checkout{who}. Commit your own work by explicit path (`git commit -F <message file> -- <your paths>`), then `git fetch` and `git push origin HEAD:main`. If the push is rejected because the remote moved, `git pull --rebase` is allowed only when no other writer has uncommitted changes in this checkout; otherwise raise it to the coordinator, who arranges a quiet moment. Do not pull, rebase or stash here meanwhile.{}",
        baseline_route(verb)
    )
}

fn main_thread_delete(path: &str) -> String {
    format!("the plain `rm {path}` (PowerShell: `Remove-Item {path}`)")
}

fn raise_to_main_thread(ctx: &Refused) -> String {
    if ctx.verb == "git restore" {
        return if ctx.main_thread {
            format!("The main thread may put these files back with {RESTORE_FORM} once no live writer holds any of them; the registry of live writers could not be read if it still refuses: retry once it can. A file a live writer holds stays refused.")
        } else {
            format!("Raise it to the main thread: once no live writer holds the files, it puts them back with {RESTORE_FORM}. A subagent has no sanctioned way.")
        };
    }
    let delete = main_thread_delete(ctx.path);
    let way = if ctx.main_thread {
        format!("A tracked file holding changes no tool of this caller wrote: commit or restore them first, then delete it. Otherwise the registry of live writers could not be read: retry {delete}.")
    } else {
        format!("Raise it to the main thread: once no live writer holds it, the main thread removes an untracked file with {delete}. A subagent has no sanctioned way.")
    };
    format!("{way} {}", stray_hint())
}

fn stray_hint() -> String {
    format!("If this file is a leftover of looking at an older revision (git checkout <rev> -- <dir>), no delete is needed: {RESTORE_TREE_FORM}, removing the strays no commit would lose.")
}

/// A named-path stash of a file this caller did not write is refused to every caller.
fn stash_way_out(refusal: &str, verb: &str) -> String {
    let why = if refusal == r::UNRECORDED {
        "No Edit or Write of this caller left these bytes (never written by a tool, or changed since)"
    } else {
        "Another session or agent wrote this file"
    };
    format!(
        "{why}. A stash naming files passes only for files this caller wrote with Write or Edit and has not changed since; no caller, the main thread included, may stash another writer's file by name, even one whose writer has ended. The pathless `git stash push -m <note>` (every tracked change of this checkout) passes only while no other writer is live in it: the main thread runs it then, and a subagent raises it to the main thread. Meanwhile commit your own work by explicit path, or read the old code with `git show HEAD:<path>`.{}",
        baseline_route(verb)
    )
}

fn way_out(refusal: &str, ctx: &Refused) -> Option<String> {
    let Refused { path, cwd, operand, verb, what, main_thread, holders } = *ctx;
    if verb.starts_with("git stash") && (refusal == r::UNRECORDED || refusal == r::OTHER_WRITER) {
        return Some(stash_way_out(refusal, verb));
    }
    Some(match refusal {
        r::NO_WRITER => "This call carries no session id, so no Write can be attributed to it.".to_string(),
        r::GLOB => "A glob is not expanded: name each file.".to_string(),
        r::MISSING => format!(
            "No such file at {}: the command is in {} at this point (a `cd` earlier in the command moves where a relative path points).",
            resolve(Style::native(), cwd, &[path]).replace('\\', "/"),
            cwd.replace('\\', "/")
        ),
        r::TRACKED => format!(
            "Tracked source: remove it with `git rm -- {path}`, so the commit shows the deletion, and commit it at once by explicit path (`git commit -F <message file> -- {path}`): until then the deletion sits staged in the index every writer of this checkout shares. {}",
            stray_hint()
        ),
        r::UNRECORDED if verb == "git restore" && main_thread => "No Edit or Write of any writer recorded these bytes (never written by a tool, or changed since): they may be the maintainer's own uncommitted edit, which a restore would destroy. Ask the maintainer before restoring them.".to_string(),
        r::UNRECORDED => format!(
            "No Edit or Write of this caller left these bytes (never written by a tool, or changed since): it stays with its writer. {}",
            raise_to_main_thread(ctx)
        ),
        r::OTHER_WRITER => format!("Another session or agent wrote this file: it stays with its writer. {}", raise_to_main_thread(ctx)),
        r::LIVE_WRITER => {
            let who = if holders.is_empty() { "A writer".to_string() } else { holders.join(" and ") };
            let act = if verb == "git restore" {
                format!("puts it back with {RESTORE_FORM}")
            } else {
                format!("removes it with {}", main_thread_delete(path))
            };
            let release = if main_thread { format!(" {RELEASE_HINT}") } else { String::new() };
            format!("{who} is live in this checkout and may still be writing this file. Once that writer has stopped or committed it, the main thread {act}.{release}")
        }
        r::UNRESOLVED => format!(
            "This delete names {operand}, which this command does not assign as one literal NAME=value segment before it, so the file it holds is unknown. Spell the path out, or assign the variable in the same command (NAME=path; rm \"$NAME\")."
        ),
        r::SWEEP if is_integration(verb) => integration_way_out(verb),
        r::SWEEP => {
            let verb = if verb.is_empty() { "This git call" } else { verb };
            let what = if what.is_empty() { String::new() } else { format!(" ({what})") };
            format!("{verb} here may take files it does not name{what}, and another writer is live in this checkout: its untracked or changed files could go. Name each file you wrote yourself (`git clean -f -- <path>`, `rm <path>`), or raise it to the main thread. A call outside the git allow-list is written plainly: a built-in git command with only the options and config keys `q gates source` lists, and no environment change in front of it or exported in the command. No shell verb is sanctioned for another writer's files.")
        }
        _ => return None,
    })
}

/// The lines for a refusal; empty for an unknown one.
pub fn delete_guidance(refusal: &str, ctx: &Refused) -> String {
    way_out(refusal, ctx).map_or_else(String::new, |way| format!("  Delete rule: {DELETE_RULE}.\n  {way}\n"))
}
