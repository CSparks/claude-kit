//! The judgement of one segment of a command.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Value};

use super::super::inert_argument_functions::is_function_call;
use super::super::merge_file_hits::merge_file_hits;
use super::super::package_install::leads_no_install;
use super::super::printed_install::prints_an_install;
use super::super::scan_types::{tagged, with_from, segment_of, Hit, ScanContext, ScanOptions};
use super::super::script_written_earlier::ancestry;
use super::super::ssh_remote_mask::mask_ssh_remote;
use super::super::test_pattern_mask::mask_test_pattern;
use super::super::Word;
use super::patterns::{has_write_word, is_one_of, pattern};
use super::tool::{inline_at, judge_tool, judge_touch, ToolCall};
use super::{kit_call, scan_all_shell_writes};
use crate::inert::inert_spans::is_reader;
use crate::inert::kit_led::kit_led;
use crate::inert::move_lines_call::move_lines_call;
use crate::inert::prose_segments::mask_kit_prose;
use crate::inert::shell_capable_code::is_shell_capable;
use crate::inert::shell_variables::expand_variables;
use crate::js;
use crate::lead_command_walk::{cleaned, command_tokens};
use crate::runner_texts::{runner_texts, RunText};
use crate::shell_cwd::command_cwd;
use crate::shell_lexer::{words, LexOptions};
use crate::shell_segments::dequoted;
use crate::targets::builds_run_args::launcher_problem;
use crate::targets::command_word::from_command_word_on;
use crate::targets::git_discards::discard_hits;
use crate::targets::git_inner_hits::git_inner_hits;
use crate::targets::patch_apply::patch_apply_hits;
use crate::targets::powershell_runs_code::runs_code;
use crate::targets::printer_substitutions::substitution_bodies;
use crate::targets::redirect_targets::redirect_targets;
use crate::targets::variable_leader::resolve_leader;

const RUN_FLAG: &str = "--run";

/// Matched against ASCII-lowered text.
static FEEDS_A_SHELL: LazyLock<Regex> = LazyLock::new(|| {
    let s = js::SPACE_CLASS;
    pattern(&format!(
        r"\|[{s}]*(?:sudo[{s}]+)?(?:(?:ba|z|da|k)?sh|pwsh|powershell)(?-u:\b)|(?-u:\b)(?:eval|source)[{s}]|(?-u:\b)(?:iex|invoke-expression)(?-u:\b)"
    ))
});

/// The blind words: every run of characters outside whitespace, quotes, backticks, operators and brackets.
fn words_in(text: &str) -> Vec<Word> {
    words(text, LexOptions { blind: true, ..LexOptions::default() })
        .into_iter()
        .map(|word| Word { w: word.raw, at: word.start })
        .collect()
}

/// The word without its directory and `.exe`.
pub(super) fn name_of(word: &str) -> String {
    let name = js::drop_path(word);
    let cut = name.len().checked_sub(4).filter(|&at| name.as_bytes()[at..].eq_ignore_ascii_case(b".exe"));
    cut.map_or_else(|| name.to_string(), |at| name[..at].to_string())
}

pub(super) fn end_of(word: &Word) -> usize {
    word.at + word.w.encode_utf16().count()
}

/// `text.slice(from)` with `from` a UTF-16 index.
pub(super) fn after(text: &str, from: usize) -> String {
    let units = js::units(text);
    js::string(js::slice(&units, from, units.len()))
}

/// A substitution body runs where its segment runs: the variables and leader values the segment reads are the body's too.
fn substitution_hits(text: &str, ctx: &ScanContext) -> Vec<Hit> {
    substitution_bodies(text)
        .iter()
        .flat_map(|body| {
            let mut options: ScanOptions = ctx.options.clone();
            options.ancestors = ancestry(ctx);
            options.outer = Some(super::super::scan_types::Outer { vars: ctx.vars.clone(), leaders: ctx.leaders.clone() });
            options.code_fed = false;
            nested(body, &options, &ctx.options.cwd)
        })
        .collect()
}

/// The hits of a command run from this one, each naming the directory its path is relative to.
fn nested(command: &str, options: &ScanOptions, cwd: &str) -> Vec<Hit> {
    scan_all_shell_writes(command, options)
        .into_iter()
        .map(|found| {
            with_from(found, |f| command_cwd(command, cwd, segment_of(f), &options.shell, options.env))
        })
        .collect()
}

/// `builds --run "<command>"`: the quoted command is judged as a direct call of it would be, and the launcher's
/// working-directory option is refused. `None` when the segment launches nothing to judge.
fn launcher_hits(text: &str, runs: &[RunText], ctx: &ScanContext) -> Option<Vec<Hit>> {
    let tokens = command_tokens(text);
    let launches = tokens.iter().any(|token| dequoted(token).replace(['"', '\''], "") == RUN_FLAG);
    let problem = if launches { launcher_problem(&tokens, &ctx.options.cwd, ctx.options.env) } else { String::new() };
    if runs.is_empty() && problem.is_empty() {
        return None;
    }
    let mut hits = Vec::new();
    if !problem.is_empty() {
        hits.push(json!({ "path": RUN_FLAG, "launcherProblem": problem }));
    }
    for run in runs {
        let mut options = ctx.options.clone();
        options.shell = run.shell.to_string();
        options.outer = None;
        options.code_fed = false;
        hits.extend(nested(&run.text, &options, &ctx.options.cwd));
    }
    Some(hits)
}

/// True when `node -e` or `python -c` leads and its code calls nothing that runs a shell.
fn inline_code_only(leader: &str, words: &[Word], text: &str) -> bool {
    if !is_one_of(leader, "node|python|python3|py") {
        return false;
    }
    let inline = inline_at(words.get(1..).unwrap_or_default(), leader.eq_ignore_ascii_case("node"));
    inline.is_some_and(|word| !is_shell_capable(&after(text, end_of(word))))
}

/// The hits of one segment.
pub fn judge_segment(segment_text: &str, ctx: &ScanContext) -> Vec<Hit> {
    let shell = ctx.options.shell.as_str();
    let cwd = ctx.options.cwd.as_str();
    let call = kit_call(&ctx.options, cwd);
    let whole = resolve_leader(segment_text, Some(&ctx.leaders));
    let prose = mask_kit_prose(&mask_ssh_remote(&whole), shell, &call, &has_write_word);
    let text = mask_test_pattern(&prose, shell);
    let words = words_in(&text);
    let Some(first) = words.first() else { return Vec::new() };
    let leader = name_of(&first.w);
    let builds = leader.eq_ignore_ascii_case("builds") || leader.eq_ignore_ascii_case("builds.cmd");
    let tokens = if builds { cleaned(&command_tokens(&text)) } else { Vec::new() };
    let runs = if builds { runner_texts(&leader, tokens.get(1..).unwrap_or_default(), shell, false) } else { Vec::new() };
    let code_words = from_command_word_on(&words, |w| w.at, &text);
    let code_leader = code_words.first().map_or_else(String::new, |w| name_of(&w.w));
    // PowerShell runs code in parentheses and `$(...)` by rules the substitution reader does not know.
    let fail_closed = shell == "powershell" && runs_code(&text);
    let own_code = !fail_closed && inline_code_only(&code_leader, code_words, &text);
    let inert = !fail_closed
        && (kit_led(&text, &call)
            || leader.eq_ignore_ascii_case("git")
            || !runs.is_empty()
            || is_reader(&leader)
            || own_code);

    let policy = ctx.options.policy;
    let mut hits: Vec<Hit> = redirect_targets(&text, inert, shell).iter().filter_map(|p| policy.hit(p)).collect();
    hits.extend(patch_apply_hits(&whole, ctx));
    if leader.eq_ignore_ascii_case("git") {
        hits.extend(merge_file_hits(&text, &ctx.options));
    }
    if ctx.options.removals.is_some() {
        hits.extend(discard_hits(&text, ctx));
        hits.extend(git_inner_hits(&expand_variables(&text, Some(&ctx.vars), shell), ctx));
    }
    if let Some(moved) = move_lines_call(&text, &call).filter(|m| !m.problem.is_empty()) {
        let problem = Value::String(moved.problem.clone());
        hits.extend(
            moved.paths.iter().filter_map(|p| policy.hit(p)).map(|h| tagged(h, [("moveLinesProblem", problem.clone())])),
        );
    }
    if builds {
        if let Some(launched) = launcher_hits(&text, &runs, ctx) {
            hits.extend(launched);
            hits.extend(substitution_hits(&whole, ctx));
            return hits;
        }
    }
    // Inline code that cannot reach a shell: its own file writes are judged, its words are code.
    if own_code {
        let Some(interpreter) = code_words.first() else { return hits };
        let call = ToolCall {
            rest: &code_words[1..],
            text: &text,
            arg_text: &after(&text, end_of(interpreter)),
        };
        let token = Value::String(interpreter.w.clone());
        hits.extend(judge_tool(&code_leader, &call, ctx).into_iter().map(|h| tagged(h, [("token", token.clone())])));
        hits.extend(substitution_hits(&whole, ctx));
        return hits;
    }
    if inert {
        hits.extend(substitution_hits(&whole, ctx));
        return hits;
    }
    let raw = if ctx.raw.is_empty() { text.as_str() } else { ctx.raw };
    let printer = leader.eq_ignore_ascii_case("echo") || leader.eq_ignore_ascii_case("printf");
    let feeds_a_shell = printer && FEEDS_A_SHELL.is_match(&raw.to_ascii_lowercase());
    // echo and printf only print their arguments unless a shell reads them.
    if !fail_closed && ((printer && !feeds_a_shell) || is_function_call(&words, &text, &ctx.functions)) {
        hits.extend(substitution_hits(&text, ctx));
        return hits;
    }
    if leader.eq_ignore_ascii_case("touch") {
        if let Some(touched) = judge_touch(&after(&text, end_of(first)), ctx) {
            hits.extend(touched);
            return hits;
        }
    }
    let install_is_argument = leads_no_install(&text, shell) && !(feeds_a_shell && prints_an_install(&text, shell));
    let mut judge = |name: &str, end: usize, token: &str| {
        if install_is_argument && name.eq_ignore_ascii_case("install") {
            return;
        }
        let from = words.iter().position(|w| w.at >= end).unwrap_or(words.len());
        let tool = ToolCall { rest: &words[from..], text: &text, arg_text: &after(&text, end) };
        let token = Value::String(token.to_string());
        hits.extend(judge_tool(&name_of(name), &tool, ctx).into_iter().map(|h| tagged(h, [("token", token.clone())])));
    };
    for word in &words {
        judge(&word.w, end_of(word), &word.w);
    }
    // The words as the shell reads them: `r"m"`, `c'p'` and `r\m` run rm and cp.
    for word in crate::shell_lexer::words(&text, LexOptions::shell(shell)) {
        if word.value != word.raw {
            judge(&word.value, word.end, &word.raw);
        }
    }
    hits
}
