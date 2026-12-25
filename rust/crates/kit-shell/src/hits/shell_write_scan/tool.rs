//! The judgement of one tool word and what follows it.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Value};

use super::super::delete_hits::delete_hits;
use super::super::in_place_edit::{edits_in_place, is_awk_tool, is_in_place_tool};
use super::super::quoted_operands::path_operands;
use super::super::scan_types::{tagged, Hit, ScanContext};
use super::super::shell_script_hits::{is_shell_interpreter, shell_script_hits};
use super::super::Word;
use super::patterns::{is_one_of, pattern, COPY_COMMANDS, DELETE_COMMANDS, MOVE_COMMANDS, WRITING_COMMANDS};
use super::read_temp_script;
use super::segment::{after, end_of};
use crate::inert::node_args::{is_node_inline_flag, node_loaded_modules};
use crate::inert::shell_variables::expand_variables;
use crate::shell_lexer::{words, LexOptions};
use crate::targets::copy_variable::copy_variable;
use crate::targets::shell_copy_target::copy_targets;
use crate::targets::touch_target::touch_targets;

static INLINE_FLAG: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(?:-[eE]|--[eE][vV][aA][lL]|-[pP]|--[pP][rR][iI][nN][tT]|-[cC]|-[cC][oO][mM][mM][aA][nN][dD])$"));
static SCRIPT_FILE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\.(?:[mM]?[jJ][sS]|[cC][jJ][sS]|[pP][yY]|[pP][sS]1)$"));

/// What follows a tool word: the later words, the segment's text and the text after the word.
pub(super) struct ToolCall<'t> {
    pub rest: &'t [Word],
    pub text: &'t str,
    pub arg_text: &'t str,
}

/// The word that hands an interpreter inline code.
pub(super) fn inline_at(words: &[Word], node: bool) -> Option<&Word> {
    words.iter().find(|r| INLINE_FLAG.is_match(&r.w) || (node && is_node_inline_flag(&r.w)))
}

fn script_text(path: &str, ctx: &ScanContext) -> String {
    ctx.options.policy.read_script(path).unwrap_or_else(|| read_temp_script(path, &ctx.start_dir, ctx.options.env))
}

fn code_hits(code: &str, ctx: &ScanContext) -> Vec<Hit> {
    if code.is_empty() { Vec::new() } else { ctx.options.policy.code_hit(code) }
}

fn judge_node_modules(operands: &[&str], text: &str, ctx: &ScanContext) -> Vec<Hit> {
    let loaded = node_loaded_modules(operands);
    let script = operands
        .iter()
        .find(|a| SCRIPT_FILE.is_match(a) && !a.starts_with('-') && !loaded.iter().any(|m| m == *a))
        .copied();
    for module in loaded.iter().map(String::as_str).chain(script) {
        let code = if module.get(..5).is_some_and(|head| head.eq_ignore_ascii_case("data:")) {
            text[text.find(module).unwrap_or(0)..].to_string()
        } else {
            script_text(module, ctx)
        };
        let found = code_hits(&code, ctx);
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

/// The destination of a copy or move is judged as a write. A proven shape also yields its source hits tagged with the path
/// each source lands at; anything else judges every operand.
fn judge_copy(tool: &str, arg_text: &str, ctx: &ScanContext) -> Vec<Hit> {
    let shell = ctx.options.shell.as_str();
    let policy = ctx.options.policy;
    let expanded = expand_variables(arg_text, Some(&ctx.vars), shell);
    let targets = copy_targets(tool, &expanded);
    let Some(proven) = targets.proven else {
        let open = copy_variable(&tool.to_lowercase(), &expanded, ctx.parts, ctx.at, Some(&ctx.vars), shell);
        let open = open.map(|found| {
            let reason = found.reason.map(|reason| reason.code());
            json!({ "tool": found.tool, "operand": found.operand, "name": found.name, "reason": reason })
        });
        return targets
            .writes
            .iter()
            .filter_map(|p| policy.hit(p))
            .map(|h| match &open {
                Some(open) => tagged(h, [("copyVariable", open.clone())]),
                None => h,
            })
            .collect();
    };
    let mut hits: Vec<Hit> = std::iter::once(&proven.destination)
        .chain(&proven.under)
        .filter_map(|p| policy.hit(p))
        .collect();
    if ctx.options.exempt_by_destination {
        for (source, landing) in proven.sources.iter().zip(&proven.landings) {
            if let Some(hit) = policy.hit(source) {
                hits.push(tagged(hit, [("outsideTo", Value::String(landing.clone()))]));
            }
        }
    }
    hits
}

fn shell_words(text: &str, shell: &str) -> Vec<String> {
    words(text, LexOptions::shell(shell)).into_iter().map(|word| word.value).collect()
}

pub(super) fn judge_tool(tool: &str, call: &ToolCall, ctx: &ScanContext) -> Vec<Hit> {
    let ToolCall { rest, text, arg_text } = *call;
    let shell = ctx.options.shell.as_str();
    let operands: Vec<&str> = rest.iter().map(|r| r.w.as_str()).collect();
    if is_one_of(tool, DELETE_COMMANDS) {
        return delete_hits(ctx, arg_text);
    }
    let blind = || operands.iter().map(|o| (*o).to_string()).collect::<Vec<_>>();
    let first_path = || {
        path_operands(arg_text, blind(), shell).iter().find_map(|p| ctx.options.policy.hit(p)).into_iter().collect()
    };
    if is_one_of(tool, WRITING_COMMANDS) || (is_one_of(tool, MOVE_COMMANDS) && ctx.options.judge_move_sources) {
        return first_path();
    }
    if is_one_of(tool, COPY_COMMANDS) {
        return judge_copy(tool, arg_text, ctx);
    }
    if is_in_place_tool(tool) || is_awk_tool(tool) {
        let mut both = blind();
        both.extend(shell_words(arg_text, shell));
        return if edits_in_place(tool, &both, text) { first_path() } else { Vec::new() };
    }
    if is_shell_interpreter(tool) {
        return shell_script_hits(rest, ctx, arg_text);
    }
    if !is_one_of(tool, "node|python|python3|py|powershell|pwsh") {
        return Vec::new();
    }
    let node = tool.eq_ignore_ascii_case("node");
    if let Some(inline) = inline_at(rest, node) {
        return code_hits(&after(text, end_of(inline)), ctx);
    }
    if node {
        return judge_node_modules(&operands, text, ctx);
    }
    operands
        .iter()
        .find(|a| SCRIPT_FILE.is_match(a))
        .map_or_else(Vec::new, |script| code_hits(&script_text(script, ctx), ctx))
}

/// A `touch` whose arguments are provably mtime-only: its file hits carry `mtimeOnly: { noCreate }`. `None` for any other
/// touch, which is judged as a write tool.
pub(super) fn judge_touch(arg_text: &str, ctx: &ScanContext) -> Option<Vec<Hit>> {
    if !ctx.touch_place_known {
        return None;
    }
    let shell = ctx.options.shell.as_str();
    let proven = touch_targets(&expand_variables(arg_text, Some(&ctx.vars), shell), shell == "powershell")?;
    let tag = json!({ "noCreate": proven.no_create });
    let hits = proven.files.iter().filter_map(|p| ctx.options.policy.hit(p));
    Some(hits.map(|h| tagged(h, [("mtimeOnly", tag.clone())])).collect())
}
