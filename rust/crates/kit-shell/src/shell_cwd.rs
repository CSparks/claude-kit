//! The directory a Bash or PowerShell command line acts in, by following its `cd` segments.

use std::collections::HashSet;

use kit_base::jspath::{join, resolve, Style};
use kit_base::{local_files, Env};
use serde_json::Value;

use crate::command_lead::from_command_word;
use crate::data_command::is_env_assignment;
use crate::js;
use crate::shell_lexer::{lex, LexOptions, TokenKind};
use crate::shell_segments::{cd_target, inert_text, segments, shell_args, to_path, Segment};
use crate::temp_variables::expand_temp_variable;

pub fn is_directory(path: &str) -> bool {
    local_files::is_dir(path)
}

/// The directory a `cd` segment names, its leading OS temp variable read the way a write's path is.
fn cd_directory(text: &str, command: &str, shell: &str, env: &Env) -> String {
    let target = cd_target(text, env);
    if target.is_empty() { target } else { expand_temp_variable(&target, command, shell, env) }
}

/// The directories a `mkdir [-p] dir...` segment makes; a later `cd` into one follows it before it exists.
fn made_directories(text: &str, cwd: &str, env: &Env) -> Vec<String> {
    let args = shell_args(text);
    match args.split_first() {
        Some((tool, rest)) if tool.eq_ignore_ascii_case("mkdir") || tool.eq_ignore_ascii_case("md") => rest
            .iter()
            .filter(|a| !a.starts_with('-'))
            .map(|a| resolve(Style::native(), cwd, &[&to_path(a, env)]))
            .collect(),
        _ => Vec::new(),
    }
}

/// Where a shell tool call starts: the payload's `cwd` when it names a directory, else `fallback`, the hook's own.
pub fn payload_start_dir<'a>(payload: &'a Value, fallback: &'a str) -> &'a str {
    payload.get("cwd").and_then(Value::as_str).filter(|cwd| !cwd.is_empty() && is_directory(cwd)).unwrap_or(fallback)
}

fn add(folders: &mut Vec<String>, more: Vec<String>) {
    for folder in more {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
}

/// Words that open, close or carry on a compound command or a function.
const STRUCTURE_WORDS: [&str; 20] = [
    "if", "then", "else", "elif", "fi", "for", "foreach", "while", "until", "do", "done", "case", "esac", "select",
    "switch", "function", "coproc", "try", "trap", "!",
];

/// The words of a loop over a list. What it runs moves the shell only by one of the words below.
const LOOP_WORDS: [&str; 3] = ["for", "do", "done"];
const FOLDER_WORDS: [&str; 5] = ["cd", "chdir", "pushd", "popd", "eval"];
const SCRIPT_WORDS: [&str; 2] = ["source", "."];

/// True when `word`, in or behind a loop, may move the shell. `starting`: it is a command's first word.
fn may_move(word: &str, starting: bool) -> bool {
    let named = |words: &[&str]| words.iter().any(|one| word.eq_ignore_ascii_case(one));
    named(&FOLDER_WORDS) || (starting && (named(&SCRIPT_WORDS) || word.starts_with(['$', '`'])))
}

/// True for the one shape in which a `cd` surely moves the shell for what follows: top-level commands joined by `&&`,
/// `;`, newlines or pipes no `cd` stands in, with no group, compound, function or background anywhere in the line.
/// With `loops`, a `for ..; do ..; done` may stand in the line too, when nothing from it on moves the shell.
fn plain_line(command: &str, shell: &str, loops: bool) -> bool {
    // Read as `segments` reads it: the data a heredoc feeds is no part of the line's shape.
    let text = inert_text(command, shell);
    let lexed = lex(&text, LexOptions { shell, flat: true, blind: false });
    if lexed.ambiguity.is_some() {
        return false;
    }
    let comments: Vec<_> =
        lexed.tokens.iter().filter(|t| t.kind == TokenKind::Comment).map(|t| t.start..t.end).collect();
    let (mut depth, mut starting) = (0i32, true);
    // Whether the command being read follows a pipe, and whether it is a `cd`: a `cd` in a pipeline moves only a subshell.
    let (mut piped, mut moves) = (false, false);
    // The `|` or `&&` with no command word after it yet, and whether a line break followed it.
    let (mut open, mut broken) = ("", false);
    let mut looped = false;
    for token in &lexed.tokens {
        if token.kind == TokenKind::Comment || comments.iter().any(|c| c.contains(&token.start)) {
            continue;
        }
        match token.kind {
            TokenKind::Op if open == "|" || !matches!(token.op, "&&" | ";" | "|") => return false,
            TokenKind::Op if depth == 0 => {
                if token.op == "|" && moves {
                    return false;
                }
                (piped, moves) = (token.op == "|", false);
                if open == "&&" {
                    broken = true;
                } else {
                    open = token.op;
                }
            }
            TokenKind::Open if token.op == "(" => return false,
            TokenKind::Open => depth += 1,
            TokenKind::Close => depth -= 1,
            TokenKind::Word => {
                let word = token.raw.as_str();
                if loops && starting && LOOP_WORDS.contains(&word) {
                    (looped, open, broken) = (true, "", false);
                    starting = word == "do";
                    continue;
                }
                if looped && may_move(&token.value, starting) {
                    return false;
                }
                let braced = word.starts_with('{') || (word.ends_with('}') && !word.contains("${"));
                let structure = starting && STRUCTURE_WORDS.contains(&word.to_ascii_lowercase().as_str());
                let cd = word.eq_ignore_ascii_case("cd");
                if braced || structure || (cd && (depth > 0 || (starting && (piped || broken)))) {
                    return false;
                }
                (open, broken) = ("", false);
                moves |= starting && cd;
            }
            _ => {}
        }
        starting = matches!(token.kind, TokenKind::Op | TokenKind::Open)
            || (starting && token.kind == TokenKind::Word && is_env_assignment(&token.raw));
    }
    true
}

/// True for a line whose `cd` steps surely move the shell for what follows them ([`plain_line`]).
pub fn is_plain_line(command: &str, shell: &str) -> bool {
    plain_line(command, shell, false)
}

/// Whether the segment after this operator starts outside the `&&` chain and the pipelines in it.
fn ends_chain(operator: &str) -> bool {
    !matches!(operator, "&&" | "|")
}

/// The state of one reading of a command line, segment by segment. A `cd` takes folders out of the set only in a
/// [`plain_line`]; in every other line it adds its target.
struct Walk<'a> {
    command: &'a str,
    shell: &'a str,
    env: &'a Env,
    plain: bool,
    /// Every folder the shell may be in.
    here: Vec<String>,
    /// Where the shell is when the `&&` chain so far stopped short.
    stopped: Vec<String>,
    /// The folder a reading that runs each `cd` in turn gives.
    moved: String,
    made: HashSet<String>,
}

impl<'a> Walk<'a> {
    fn new(command: &'a str, start: &str, shell: &'a str, env: &'a Env, plain: bool) -> Walk<'a> {
        Walk {
            command,
            shell,
            env,
            plain,
            here: vec![start.to_string()],
            stopped: Vec::new(),
            moved: start.to_string(),
            made: HashSet::new(),
        }
    }

    fn step(&mut self, part: &Segment) {
        if ends_chain(part.after) {
            add(&mut self.here, std::mem::take(&mut self.stopped));
        }
        let mut text = js::trim(&part.text);
        self.made.extend(made_directories(text, &self.moved, self.env));
        if !self.plain {
            // Past the grouping and compound words, so a `cd` behind them still adds its folder.
            text = from_command_word(text.trim_start_matches(['{', '(', ' '])).trim_end_matches([')', '}', ' ']);
        }
        let target = cd_directory(text, self.command, self.shell, self.env);
        if target.is_empty() {
            return;
        }
        let made = &self.made;
        let enter = |from: &str| {
            let next = resolve(Style::native(), from, &[&target]);
            if is_directory(&next) || made.contains(&next) { next } else { from.to_string() }
        };
        self.moved = enter(&self.moved);
        let entered: Vec<String> = self.here.iter().map(|from| enter(from)).collect();
        if self.plain {
            let before = std::mem::take(&mut self.here);
            if part.after == "&&" {
                add(&mut self.stopped, before);
            }
        }
        add(&mut self.here, entered);
    }

    /// The set before `next`: past the last segment there is nothing a stopped chain would still run.
    fn folders_before(&self, next: Option<&Segment>) -> Vec<String> {
        let mut here = self.here.clone();
        if next.is_some_and(|p| ends_chain(p.after)) {
            add(&mut here, self.stopped.clone());
        }
        here
    }
}

/// Every folder the shell may be in at segment `upto`, and the one a reading that runs each `cd` in turn gives.
fn folders(command: &str, start: &str, upto: Option<usize>, shell: &str, env: &Env) -> (Vec<String>, String) {
    let parts = segments(command, shell).parts;
    let upto = upto.unwrap_or(parts.len()).min(parts.len());
    let mut walk = Walk::new(command, start, shell, env, plain_line(command, shell, false));
    for part in parts.iter().take(upto) {
        walk.step(part);
    }
    (walk.folders_before(parts.get(upto)), walk.moved)
}

fn in_a_repo(folder: &str) -> bool {
    std::path::Path::new(folder).ancestors().filter_map(|at| at.to_str()).any(|at| local_files::exists(&join(Style::native(), &[at, ".git"])))
}

/// The directory after every `cd <dir>` segment naming an existing directory; `start` when none. With `upto` (a segment
/// index) only the segments before it count. Where it is not certain which folder the shell is in, a folder inside a
/// repository is answered, so the caller judges the command as inside it.
pub fn command_cwd(command: &str, start: &str, upto: Option<usize>, shell: &str, env: &Env) -> String {
    let (here, moved) = folders(command, start, upto, shell, env);
    answered(here, moved)
}

/// [`command_cwd`] before each segment of `parts`, the segments of `command`, from one reading of the line.
pub fn command_cwd_each(command: &str, parts: &[Segment], start: &str, shell: &str, env: &Env) -> Vec<String> {
    each(Walk::new(command, start, shell, env, plain_line(command, shell, false)), parts)
}

/// [`command_cwd_each`] for a judge of reads: a `cd` in front of a loop that moves the shell nowhere is followed into it.
/// A judge of writes keeps the narrower reading.
pub fn read_cwd_each(command: &str, parts: &[Segment], start: &str, shell: &str, env: &Env) -> Vec<String> {
    each(Walk::new(command, start, shell, env, plain_line(command, shell, true)), parts)
}

fn each(mut walk: Walk, parts: &[Segment]) -> Vec<String> {
    parts
        .iter()
        .map(|part| {
            let answer = answered(walk.folders_before(Some(part)), walk.moved.clone());
            walk.step(part);
            answer
        })
        .collect()
}

fn answered(here: Vec<String>, moved: String) -> String {
    let certain = here.len() == 1 && here[0] == moved;
    if certain || (here.contains(&moved) && in_a_repo(&moved)) {
        return moved;
    }
    let inside = here.iter().find(|folder| in_a_repo(folder)).cloned();
    inside.unwrap_or_else(|| if here.contains(&moved) { moved } else { here.into_iter().next().unwrap_or(moved) })
}
