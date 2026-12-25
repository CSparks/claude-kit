//! The hits of a command a git call runs (`rebase -x|--exec`, `bisect run`), judged by the rules of a command typed
//! alone. Git runs it from the top of the work tree, so its hits carry `from`, that directory. A command nested past the
//! depth limit, or one whose quoting cannot be split, is a sweep.

use kit_base::jspath::{resolve, Style};
use kit_base::paths::git_root;
use serde_json::Value;

use crate::hits::scan_types::{with_from, Hit, ScanContext, Sweep};
use crate::hits::shell_write_scan::judge_segment;
use crate::inert::git_run_commands::{git_run_commands, raw_git_call};
use crate::inert::shell_variables::assigned_values;
use crate::lead_command_walk::{lead_command_hits, Call, Lead, MAX_NESTING};
use crate::git_subcommand::GitCommand;
use crate::shell_segments::segments;

const INNER_SHELL: &str = "bash";

fn sweep_of(ctx: &ScanContext, what: &str) -> Hit {
    let sweep = Sweep { verb: "a command run by git", path: "./*", what, always: false };
    ctx.options.removals.map_or(Value::Null, |removals| removals.sweep(&sweep))
}

fn inner_hits(text: &str, call: &GitCommand, ctx: &ScanContext) -> Vec<Hit> {
    let depth = ctx.depth + 1;
    if depth > MAX_NESTING {
        return vec![sweep_of(ctx, "git calls nested past the depth limit")];
    }
    let parts = segments(text, INNER_SHELL);
    if parts.ambiguous() {
        return vec![sweep_of(ctx, "a command run by git whose quoting cannot be split")];
    }
    let dir = if call.dir.is_empty() { "." } else { call.dir.as_str() };
    let root = git_root(&resolve(Style::native(), &ctx.options.cwd, &[dir]), ctx.options.env);
    let from = if root.is_empty() { ctx.options.cwd.clone() } else { root };
    let values = assigned_values(&parts, INNER_SHELL);
    let mut scope = ScanContext { parts: &parts, depth, touch_place_known: false, ..ctx.clone() };
    scope.options.shell = INNER_SHELL.to_string();
    scope.options.cwd.clone_from(&from);
    let mut hits = Vec::new();
    for (at, segment) in parts.parts.iter().enumerate() {
        scope.at = at;
        scope.vars = values.get(at).cloned().unwrap_or_default();
        let judged = judge_segment(&segment.text, &scope);
        hits.extend(judged.into_iter().map(|found| with_from(found, |_| from.clone())));
    }
    hits
}

struct GitCalls<'a, 'b>(&'a ScanContext<'b>);

impl Lead for GitCalls<'_, '_> {
    type Hit = Hit;

    fn is_lead(&self, name: &str, _rest: &[String]) -> bool {
        name.eq_ignore_ascii_case("git")
    }

    fn hits_of(&mut self, _words: &[String], call: &Call) -> Vec<Hit> {
        let Some(git) = raw_git_call(call.text) else { return Vec::new() };
        let mut scoped = self.0.clone();
        scoped.options.shell = call.shell.to_string();
        let texts = git_run_commands(&git, false).texts;
        texts.iter().flat_map(|text| inner_hits(text, &git, &scoped)).collect()
    }
}

/// The hits of every command a git call of the segment runs.
pub fn git_inner_hits(text: &str, ctx: &ScanContext) -> Vec<Hit> {
    lead_command_hits(text, &ctx.options.shell, &mut GitCalls(ctx))
}
