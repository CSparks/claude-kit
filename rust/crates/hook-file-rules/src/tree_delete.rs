//! Which paths a shell delete command removes inside a checkout (hooks/lib/tree-delete.mjs): the delete commands of a
//! line (`rm`, `rmdir`, `del`, `Remove-Item`), their targets resolved against the cwd (following `cd`), kept when they
//! sit inside `root` and are not build output or `.git`. A path the shell would expand (`$VAR`, `$(…)`, `%VAR%`, `~`)
//! is unknown, so it is never resolved against the checkout; a `cd` to one leaves the directory unknown for the
//! relative paths that follow.
//!
//! A word whose shell reading differs from its written one (a bash backslash before a letter) is judged by both; the
//! shell reading is skipped only when it names no existing path and holds no glob, so it removes nothing.
//!
//! Stricter than the JavaScript (DIFFERENCES.md): a delete behind a wrapper or a grouping word (`sudo rm`,
//! `then rm`) is a delete.

use std::path::Path;

use kit_base::jspath::{is_absolute, resolve, Style};
use kit_base::msys_path::msys_to_native;
use kit_base::Env;
use kit_shell::command_lead::{command_word_index, WalkOptions};
use kit_shell::inert::guard::relative;
use kit_shell::shell_lexer::{words, LexOptions, Token};
use kit_shell::shell_segments::{cd_target, segments};

use crate::pattern::lazy;

const BUILD_OUTPUT: &[&str] = &["target", "node_modules", "dist", "build"];

fn expands(word: &str) -> bool {
    lazy!(r#"[$`]|%[^%\t\n\x0B\x0C\r ]+%|^["']?~"#).is_match(word)
}

fn is_delete(word: &str) -> bool {
    let name = lazy!(r"[^\n\r]*[\\/]").replacen(word, 1, "");
    lazy!(r"^(?i-u:rm|rmdir|del|erase|unlink|remove-item|ri)$").is_match(&name)
}

/// The words a delete command takes: after the leading word, else after the command a wrapper runs.
fn operands(tok: &[Token]) -> Option<&[Token]> {
    let grouped = tok.iter().take_while(|t| matches!(t.value.as_str(), "{" | "!")).count();
    let tok = &tok[grouped..];
    let first = tok.first()?;
    if is_delete(&first.value) {
        return Some(&tok[1..]);
    }
    let values: Vec<&str> = tok.iter().map(|t| t.value.as_str()).collect();
    let at = command_word_index(&values, &WalkOptions { extra_wrapper: None, operands: &[], strict: false })?;
    is_delete(values[at]).then(|| &tok[at + 1..])
}

/// The directory after a `cd`: `None` while it cannot be known (an expanded path, or a relative step from an unknown
/// one).
fn moved(here: Option<&str>, dir: &str, cwd: &str) -> Option<String> {
    let style = Style::native();
    if expands(dir) || (here.is_none() && !is_absolute(style, dir)) {
        return None;
    }
    Some(resolve(style, cwd, &[here.unwrap_or(""), dir]))
}

fn within(base: &str, abs: &str) -> Option<String> {
    let rel = relative(base, abs);
    (!rel.is_empty() && !rel.starts_with("..") && !is_absolute(Style::native(), &rel)).then_some(rel)
}

/// The absolute paths `command` deletes inside `root`. `shell` is `shell_of_tool` of the payload, or empty for the
/// quoting rules of an unknown shell. With ambiguous quoting no path can be resolved: a delete word anywhere makes the
/// whole checkout the target.
pub fn tree_delete_targets(command: &str, root: &str, cwd: &str, shell: &str, env: &Env) -> Vec<String> {
    let split = segments(command, shell);
    if split.ambiguous() {
        let word = lazy!(r"(?-u:\b)(?i-u:rm|rmdir|del|erase|unlink|remove-item|ri)(?-u:\b)");
        return if word.is_match(command) { vec![root.to_string()] } else { Vec::new() };
    }
    let style = Style::native();
    let mut hits: Vec<String> = Vec::new();
    let mut here = Some(cwd.to_string());
    for part in &split.parts {
        let dir = cd_target(kit_base::jstext::trim(&part.text), env);
        if !dir.is_empty() {
            here = moved(here.as_deref(), &dir, cwd);
            continue;
        }
        let tok = words(&part.text, LexOptions::shell(shell));
        for word in operands(&tok).unwrap_or_default() {
            if expands(&word.raw) {
                continue;
            }
            let shell_reading = (word.value != word.literal).then_some((word.value.as_str(), true));
            for (reading, shell_only) in std::iter::once((word.literal.as_str(), false)).chain(shell_reading) {
                if reading.starts_with('-') {
                    continue;
                }
                let path = msys_to_native(reading, env.is_windows(), &env.temp_dir());
                if here.is_none() && !is_absolute(style, &path) {
                    continue;
                }
                let abs = resolve(style, cwd, &[here.as_deref().unwrap_or(""), &path]);
                if shell_only && !reading.contains(['*', '?', '[']) && !Path::new(&abs).exists() {
                    continue;
                }
                let Some(inside) = within(root, &abs) else { continue };
                let top = inside.split(['\\', '/']).next().unwrap_or("");
                if !BUILD_OUTPUT.contains(&top) && top != ".git" && !hits.contains(&abs) {
                    hits.push(abs);
                }
            }
        }
    }
    hits
}

#[cfg(test)]
mod tests;
