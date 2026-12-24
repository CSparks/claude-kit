//! The words of each segment, the scripts the line writes, their copies and what runs them.

use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;
use regex::Regex;

use crate::inert::heredoc_split::HeredocBody;
use crate::inert::shell_variables::{expand_variables, Values};
use crate::js::{self, SPACE_CLASS};
use crate::shell_lexer::{lex, LexOptions, TokenKind};
use crate::shell_segments::Segments;
use crate::targets::redirect_targets::redirect_targets;
use crate::targets::{ascii_any_case, fancy, pattern};

/// A word of a segment after the line's variables expand.
pub(super) struct ScriptWord {
    pub value: String,
    /// The target of an output redirect.
    pub output: bool,
    /// A word a redirection names.
    pub redirect: bool,
}

/// A file the line writes, and the text it gets.
#[derive(Clone)]
pub(super) struct Script {
    pub path: String,
    pub body: String,
    /// The segment that writes it; `None` for a heredoc's.
    pub segment: Option<usize>,
}

pub(super) fn python() -> String {
    let (python, pypy, py, exe) =
        (ascii_any_case("python"), ascii_any_case("pypy"), ascii_any_case("py"), ascii_any_case("exe"));
    format!(r"(?<![A-Za-z0-9_.-])(?:{python}[0-9.]*|{pypy}[0-9.]*|{py})(?:\.{exe})?(?![A-Za-z0-9_-])")
}

pub(super) fn node() -> String {
    let (node, js, exe) = (ascii_any_case("node"), ascii_any_case("js"), ascii_any_case("exe"));
    format!(r"(?<![A-Za-z0-9_.-]){node}(?:{js})?(?:\.{exe})?(?![A-Za-z0-9_-])")
}

pub(super) fn shell() -> String {
    let prefixes = ascii_any_case("ba|z|da|k|c|tc|fi|a");
    let sh = ascii_any_case("sh");
    let others = ascii_any_case("source|eval|exec|pwsh|powershell");
    format!(r"(?<![A-Za-z0-9_.-])(?:(?:{prefixes})?{sh}|{others})(?![A-Za-z0-9_-])|^[{SPACE_CLASS}]*\.[{SPACE_CLASS}]")
}

static PYTHON: LazyLock<FancyRegex> = LazyLock::new(|| fancy(&python()));
static NODE: LazyLock<FancyRegex> = LazyLock::new(|| fancy(&node()));
static SHELL: LazyLock<FancyRegex> = LazyLock::new(|| fancy(&shell()));
static READER: LazyLock<Regex> = LazyLock::new(|| {
    let names = ascii_any_case(
        "cat|less|more|head|tail|wc|ls|stat|file|diff|cmp|rm|chmod|touch|grep|egrep|fgrep|rg|echo|printf|test|md5sum",
    );
    let (sha, sum) = (ascii_any_case("sha"), ascii_any_case("sum"));
    pattern(&format!(r"^(?:{names}|\[|{sha}[0-9]*{sum})$"))
});
static COPIER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!("^(?:{})$", ascii_any_case("cp|mv|install|ln|rsync|copy|move|copy-item|move-item")))
});
static TEE: LazyLock<Regex> = LazyLock::new(|| pattern(&format!("^{}$", ascii_any_case("tee"))));
static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_][A-Za-z0-9_]*="));
static OPEN_PIECE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"^[A-Za-z0-9_./~:-]*(?:\$\{{?[A-Za-z0-9_]+\}}?|[*?]|\[[^\]{SPACE_CLASS}]+\])[A-Za-z0-9_./~:*?$\{{\}}\[\]-]*$"
    ))
});

fn file_name(path: &str) -> String {
    let name = js::drop_path(path);
    if name.is_empty() { path.to_string() } else { name.into_owned() }
}

fn same_file(word: &str, path: &str) -> bool {
    word == path
        || file_name(word) == file_name(path)
        || word.split(js::is_space).any(|piece| OPEN_PIECE.is_match(piece))
        || path.contains(['$', '`', '*', '?', '['])
}

fn is_operand(word: &ScriptWord) -> bool {
    !word.output && !word.value.starts_with('-')
}

/// The command word of a segment: the first that is no redirect target and no assignment.
fn lead_of<'a>(words: impl Iterator<Item = &'a ScriptWord>) -> &'a str {
    let mut words = words.filter(|w| !w.redirect && !ASSIGNMENT.is_match(&w.value));
    words.next().map_or("", |w| w.value.as_str())
}

pub(super) fn words_of(text: &str, vars: Option<&Values>, shell: &str) -> Vec<ScriptWord> {
    let tokens = lex(&expand_variables(text, vars, shell), LexOptions::shell(shell)).tokens;
    let mut words = Vec::new();
    let mut previous = "";
    for token in &tokens {
        if token.kind == TokenKind::Word {
            words.push(ScriptWord {
                value: token.value.clone(),
                output: previous.contains('>'),
                redirect: token.redirect,
            });
        }
        previous = if token.kind == TokenKind::Redirect { token.op } else { "" };
    }
    words
}

// The segment without its bash comment: bash runs nothing from a comment to the line's end, so it writes no script.
fn uncommented(text: &str, shell: &str) -> String {
    if shell != "bash" {
        return text.to_string();
    }
    let tokens = lex(text, LexOptions::shell(shell)).tokens;
    match tokens.iter().find(|t| t.kind == TokenKind::Comment) {
        Some(comment) => js::string(js::slice(&js::units(text), 0, comment.start)),
        None => text.to_string(),
    }
}

pub(super) fn written_scripts(parts: &Segments, shell: &str, heredocs: &[HeredocBody]) -> Vec<Script> {
    let mut scripts: Vec<Script> = heredocs
        .iter()
        .flat_map(|h| h.targets.iter().map(|path| Script { path: path.clone(), body: h.body.clone(), segment: None }))
        .collect();
    for (segment, part) in parts.parts.iter().enumerate() {
        let text = uncommented(&part.text, shell);
        let targets = if text.contains("<<") { Vec::new() } else { redirect_targets(&text, false, shell) };
        let words = words_of(&text, None, shell);
        let body: Vec<&str> = words.iter().filter(|w| !w.redirect).map(|w| w.value.as_str()).collect();
        let body = body.join("\n");
        scripts.extend(targets.into_iter().map(|path| Script { path, body: body.clone(), segment: Some(segment) }));
    }
    scripts.retain(|s| !js::trim(&s.body).is_empty());
    scripts
}

pub(super) fn reads_file(words: &[ScriptWord], path: &str) -> bool {
    words.iter().any(|w| is_operand(w) && same_file(&w.value, path))
}

/// The files a pipeline unit writes besides its copies: each output redirect target and each operand of a tee.
fn unit_outputs(words: &[&ScriptWord]) -> Vec<String> {
    let mut out: Vec<String> = words.iter().filter(|w| w.output).map(|w| w.value.clone()).collect();
    for (i, word) in words.iter().enumerate() {
        if TEE.is_match(&file_name(&word.value)) && is_operand(word) {
            out.extend(words[i + 1..].iter().filter(|w| is_operand(w)).map(|w| w.value.clone()));
        }
    }
    out
}

fn add(all: &mut Vec<Script>, path: &str, script: &Script) {
    if !all.iter().any(|s| s.path == path && s.body == script.body) {
        all.push(Script { path: path.to_string(), body: script.body.clone(), segment: script.segment });
    }
}

/// Every copy of a written file is a written file with the same text: a copy, move or link segment, and any pipeline
/// unit that reads it and writes a file.
pub(super) fn with_copies(scripts: Vec<Script>, words: &[Vec<ScriptWord>], units: &[Vec<usize>]) -> Vec<Script> {
    let mut all = scripts;
    for _ in 0..words.len() {
        for segment in words {
            let operands: Vec<&ScriptWord> = segment.iter().filter(|w| is_operand(w)).collect();
            if !COPIER.is_match(lead_of(operands.iter().copied())) || operands.len() <= 2 {
                continue;
            }
            let Some(last) = operands.last() else { continue };
            for script in all.clone() {
                if operands[1..operands.len() - 1].iter().any(|w| same_file(&w.value, &script.path)) {
                    add(&mut all, &last.value, &script);
                }
            }
        }
        for unit in units {
            let unit_words: Vec<&ScriptWord> = unit.iter().flat_map(|&i| &words[i]).collect();
            for script in all.clone() {
                if unit_words.iter().any(|w| is_operand(w) && same_file(&w.value, &script.path)) {
                    for path in unit_outputs(&unit_words) {
                        add(&mut all, &path, &script);
                    }
                }
            }
        }
    }
    all
}

/// The interpreter kinds the pipeline that holds a segment runs the file with.
pub(super) fn run_kinds(unit_text: &str, words: &[ScriptWord], path: &str) -> Vec<&'static str> {
    let lead = lead_of(words.iter());
    let direct = !lead.is_empty() && !READER.is_match(lead) && !COPIER.is_match(lead) && same_file(lead, path);
    let found = |re: &FancyRegex| re.is_match(unit_text).unwrap_or(true);
    let kinds = [("python", found(&PYTHON)), ("node", found(&NODE)), ("shell", found(&SHELL) || direct)];
    kinds.into_iter().filter(|(_, runs)| *runs).map(|(kind, _)| kind).collect()
}

/// The pipeline units of the line: each a list of consecutive segment indexes joined by `|`.
pub(super) fn pipeline_units(parts: &Segments) -> Vec<Vec<usize>> {
    let mut units: Vec<Vec<usize>> = Vec::new();
    for (index, segment) in parts.parts.iter().enumerate() {
        match units.last_mut().filter(|_| index > 0 && segment.after == "|") {
            Some(unit) => unit.push(index),
            None => units.push(vec![index]),
        }
    }
    units
}
