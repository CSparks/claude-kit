//! The git calls that delete, hide or overwrite files of the work tree, read the way a gate reads an `rm`: `git clean`,
//! `git rm -f`, `git stash` push, save or bare, `git checkout [<rev>] -- <path>`, `git restore <path>`,
//! `git reset --hard`, `git pull` and `git rebase` (an autostash or a rebase moves every tracked change),
//! `git merge --autostash` (refused whether or not another writer is live) and the forcing forms of switch,
//! checkout-index, read-tree, worktree remove and submodule update. A call that removes nothing another writer could
//! lose is not judged.

mod blind;
mod judge;

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::pattern;
use crate::git_subcommand::{git_command, GitCommand};
use crate::hits::scan_types::{tagged, Hit, ScanContext, Sweep};
use crate::inert::git_call_policy::{git_call_problem, GitLine};
use crate::inert::git_run_commands::raw_git_call;
use crate::inert::shell_variables::expand_variables;
use crate::lead_command_walk::{lead_command_hits, Call, Lead};

pub use blind::discards_blind;
pub use judge::{git_discard, Discard};

const WHOLE_TREE: &str = "every file under the directory";
const OUTSIDE_ALLOW_LIST: &str = "a git call outside the allow-list";
const TOO_MANY_GROUPS: &str = "a command with too many groups to read";

// `status).Count`: a `status` with the closers of its groups and their property reads stuck to it, and nothing else.
static CLOSED_STATUS: LazyLock<Regex> = LazyLock::new(|| pattern(r"^status\)+(?:\.[A-Za-z0-9_]+\)+)*(?:\.[A-Za-z0-9_]+)?$"));
static UNRESOLVED: LazyLock<Regex> = LazyLock::new(|| pattern(r"[$`]"));

// A grouped status read and nothing after it: any further word leaves the call to the allow-list, which refuses it.
fn lone_closed_status(git: &GitCommand) -> bool {
    git.args.is_empty() && CLOSED_STATUS.is_match(&git.sub)
}

struct Discards<'a, 'b>(&'a ScanContext<'b>);

impl Discards<'_, '_> {
    fn sweep(&self, verb: &str, path: &str, what: &str, always: bool) -> Hit {
        let sweep = Sweep { verb, path, what, always };
        self.0.options.removals.map_or(Value::Null, |removals| removals.sweep(&sweep))
    }
}

impl Lead for Discards<'_, '_> {
    type Hit = Hit;

    fn is_lead(&self, name: &str, _rest: &[String]) -> bool {
        name.eq_ignore_ascii_case("git")
    }

    fn hits_of(&mut self, words: &[String], call: &Call) -> Vec<Hit> {
        let git = git_command(words.get(1..).unwrap_or_default());
        let written = raw_git_call(call.text).unwrap_or_else(|| git.clone());
        // `(git status).Count` read whole: the walker judges the group's own `git status`.
        if lone_closed_status(&written) {
            return Vec::new();
        }
        // The walker strips a leading `$` from a word, so a variable no segment assigned shows only in the call's own text.
        let open = UNRESOLVED.is_match(call.text);
        let base = if !git.dir.is_empty() && !open { git.dir.as_str() } else { "." };
        let everything = format!("{base}/*");
        let line = GitLine { lead: call.lead, raw: self.0.raw, shell: call.shell, blind: false, env: self.0.options.env };
        let problem = git_call_problem(&written, &line);
        let mut hits = Vec::new();
        if !problem.is_empty() {
            hits.push(self.sweep(OUTSIDE_ALLOW_LIST, &everything, &problem, false));
        }
        let cwd = &self.0.options.cwd;
        let Some(found) = git_discard(&git, cwd, self.0.options.env) else { return hits };
        let placed = found.files.iter().map(|p| if git.dir.is_empty() { p.clone() } else { format!("{}/{p}", git.dir) });
        let tags = |hit: Hit| tagged(hit, [("deletes", Value::Bool(true)), ("discard", Value::from(found.verb.clone()))]);
        hits.extend(placed.filter_map(|p| self.0.options.policy.hit(&p)).map(tags));
        let wide = match (found.sweep.as_str(), open) {
            ("", false) => "",
            ("", true) => WHOLE_TREE,
            (sweep, _) => sweep,
        };
        if !wide.is_empty() {
            hits.push(self.sweep(&found.verb, &everything, wide, found.always));
        }
        hits
    }

    // A command that cannot be read whole is refused whether or not another writer is live.
    fn too_many(&mut self, _call: &Call) -> Vec<Hit> {
        vec![self.sweep(TOO_MANY_GROUPS, "./*", "it cannot be read whole, so no discard in it can be ruled out", true)]
    }
}

/// The hits of every git call in the segment `text`, found past wrappers and in commands it runs. A call outside the
/// allow-list is a sweep; any other call's named file the policy accepts is tagged `deletes` and `discard`.
pub fn discard_hits(text: &str, ctx: &ScanContext) -> Vec<Hit> {
    let text = expand_variables(text, Some(&ctx.vars), &ctx.options.shell);
    lead_command_hits(&text, &ctx.options.shell, &mut Discards(ctx))
}
