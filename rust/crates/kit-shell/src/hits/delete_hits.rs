//! The hits of a delete command (`rm`, `del`, `erase`, `unlink`, `Remove-Item`).
//!
//! Every hit carries `deletes: true`. With `removals` the operands are read after the command's own literal variables
//! expand, and the ones no segment resolves to a file are the caller's `unresolved` hits. The operands are every word
//! either reading finds: the shell's (substitutions split open) and the blind one that splits at every quote and bracket.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::delete_operands::{delete_operand_text, is_status_parameter};
use super::scan_types::{tagged, Hit, ScanContext};
use crate::inert::shell_variables::expand_variables;
use crate::js;
use crate::shell_lexer::{lex, words, LexOptions, TokenKind};
use crate::targets::powershell_parameter::{is_path_parameter, parameter_of};

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static RECURSIVE_BASH: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:-[A-Za-z]*[rR][A-Za-z]*|--recursive)$"));
static RECURSIVE_POWERSHELL: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[rR](?:[eE][cC][A-Za-z]*)?$"));
static POWERSHELL_SUBEXPRESSION: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"(?:^|[{}])@?\(", js::SPACE_CLASS)));
static SWITCH: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^--?[A-Za-z][A-Za-z0-9_-]*(?::[^\n\r\u{2028}\u{2029}]*)?$"));

/// The path components that decide which files a delete removes: the last one, or all of them when it is recursive.
fn deciding_parts(operand: &str, recursive: bool) -> Vec<&str> {
    let parts: Vec<&str> = operand.split(['\\', '/']).filter(|p| !p.is_empty() && *p != ".").collect();
    let from = if recursive { 0 } else { parts.len().saturating_sub(1) };
    parts[from..].to_vec()
}

/// A switch names no file; a PowerShell path parameter written with a colon names its value.
fn named_operands(words: &[String]) -> Vec<String> {
    words
        .iter()
        .filter_map(|word| {
            if !SWITCH.is_match(word) {
                return Some(word.clone());
            }
            let parameter = parameter_of(word)?;
            parameter.value.filter(|value| is_path_parameter(&parameter.name) && !value.is_empty())
        })
        .collect()
}

struct Operands {
    words: Vec<String>,
    /// How many unquoted `$(...)` the text opens.
    substitutions: usize,
}

/// The operand words of both readings, status parameters dropped.
fn file_operands(text: &str, shell: &str) -> Operands {
    let lexed = lex(text, LexOptions { shell, flat: true, ..LexOptions::default() });
    let read = lexed.tokens.iter().filter(|t| t.kind == TokenKind::Word).map(|t| t.literal.clone());
    let blind = words(text, LexOptions { blind: true, ..LexOptions::default() }).into_iter().map(|t| t.raw);
    let mut seen = HashSet::new();
    let words = read.chain(blind).filter(|w| seen.insert(w.clone()) && !is_status_parameter(w)).collect();
    let substitutions = lexed.tokens.iter().filter(|t| t.kind == TokenKind::Open && t.op == "$(").count();
    Operands { words, substitutions }
}

/// The delete operands no segment of the command resolves to a file, and how each is shown.
fn unresolved_operands(found: &Operands, arg_text: &str, ctx: &ScanContext) -> (Vec<String>, Vec<String>) {
    let power = ctx.options.shell == "powershell";
    let recursion = if power { &RECURSIVE_POWERSHELL } else { &RECURSIVE_BASH };
    let recursive = found.words.iter().any(|o| recursion.is_match(o));
    let substituted = |o: &str| o.contains("$(") || (!power && o.contains('`'));
    let open: Vec<String> = named_operands(&found.words)
        .into_iter()
        .filter(|o| {
            substituted(o)
                || (o.contains('$')
                    && (deciding_parts(o, recursive).iter().any(|p| p.contains('$')) || ctx.options.policy.hit(o).is_some()))
        })
        .collect();
    let mut shown: Vec<String> =
        open.iter().map(|o| if o == "$" { "$(...)".to_string() } else { o.clone() }).collect();
    shown.extend(std::iter::repeat_n("$(...)".to_string(), found.substitutions));
    if !power && arg_text.contains('`') {
        shown.push("`...`".to_string());
    }
    if power && POWERSHELL_SUBEXPRESSION.is_match(arg_text) {
        shown.push("(...)".to_string());
    }
    (open, shown)
}

fn deleting(hit: Hit) -> Hit {
    tagged(hit, [("deletes", Value::Bool(true))])
}

pub fn delete_hits(ctx: &ScanContext, all_arg_text: &str) -> Vec<Hit> {
    let shell = ctx.options.shell.as_str();
    let policy = ctx.options.policy;
    let arg_text = delete_operand_text(all_arg_text, shell);
    let Some(removals) = ctx.options.removals else {
        let operands = named_operands(&file_operands(&arg_text, shell).words);
        return operands.iter().filter_map(|o| policy.hit(o)).map(deleting).collect();
    };
    let found = file_operands(&expand_variables(&arg_text, Some(&ctx.vars), shell), shell);
    let (open, shown) = unresolved_operands(&found, &arg_text, ctx);
    let mut hits: Vec<Hit> = named_operands(&found.words)
        .iter()
        .filter(|o| !open.contains(o))
        .filter_map(|o| policy.hit(o))
        .map(deleting)
        .collect();
    hits.extend(shown.iter().map(|o| deleting(removals.unresolved(o))));
    hits
}
