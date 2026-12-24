//! The words of the segment that holds a token: its lead word, its interpreter tokens and the files it writes.

use std::sync::LazyLock;

use regex::Regex;

use super::super::inert_spans::is_interpreter;
use crate::js;
use crate::shell_lexer::{Token, TokenKind};

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

// Matched against ASCII-lowered names (JavaScript's `i` flag).
static IMAGE_WORD: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?:^|/)(?:node(?:js)?|python[0-9.]*|pypy[0-9.]*)(?::[a-z0-9_.-]+)?$"));
static CONTAINER_RUNNER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:docker|podman|nerdctl)(?:\.exe)?$"));
static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_][A-Za-z0-9_]*="));
static WRAPPERS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(?:env|sudo|doas|command|builtin|exec|eval|nohup|time|nice|ionice|timeout|stdbuf|setsid|xargs|unbuffer|chroot|runuser|su|watch|caffeinate|script|strace|ltrace|taskset|chrt|flock|busybox|winpty|cmd|start|call|nsenter|unshare|systemd-run|fakeroot|fakechroot|proot|bwrap|firejail|setpriv|runas|ssh|sshpass|parallel|rlwrap|npx|pnpx|bunx|uvx|uv|pipx|poetry|pdm|hatch|conda|mamba|pyenv|nvm|fnm|volta|asdf|mise|direnv|dotenv|cross|wsl|msys2|cygwin|bash|sh|zsh|dash|ksh|pwsh|powershell|exec|gosu|su-exec|chpst|numactl|perf|valgrind|gdb|lldb|then|do|else|if|while|until|\{|!)$")
});

pub(super) fn is_assignment(word: &str) -> bool {
    ASSIGNMENT.is_match(word)
}

/// The word holds a variable or a substitution.
pub(super) fn unread_lead(raw: &str) -> bool {
    raw.contains(['$', '`'])
}

pub(super) fn is_boundary(token: &Token) -> bool {
    matches!(token.kind, TokenKind::Op | TokenKind::Close)
}

fn name_of(token: &Token) -> String {
    js::drop_path(&token.value).into_owned()
}

fn plain_word(token: &Token) -> bool {
    token.kind == TokenKind::Word && !token.redirect
}

fn is_interpreter_word(token: &Token) -> bool {
    plain_word(token) && is_interpreter(&name_of(token))
}

fn is_image_word(value: &str) -> bool {
    IMAGE_WORD.is_match(&value.to_ascii_lowercase())
}

fn segment_start(tokens: &[Token], index: usize) -> usize {
    let mut first = index;
    while first > 0 && !matches!(tokens[first - 1].kind, TokenKind::Op | TokenKind::Open | TokenKind::Close) {
        first -= 1;
    }
    first
}

pub(super) struct SegmentWords {
    pub lead: String,
    pub unread: bool,
    /// Token indexes.
    pub interpreters: Vec<usize>,
}

pub(super) fn segment_words(tokens: &[Token], index: usize) -> SegmentWords {
    let words: Vec<usize> = (segment_start(tokens, index)..tokens.len())
        .take_while(|&i| !is_boundary(&tokens[i]))
        .filter(|&i| plain_word(&tokens[i]))
        .collect();
    let lead_at = words.iter().position(|&i| !is_assignment(&name_of(&tokens[i])));
    let lead = lead_at.map(|at| name_of(&tokens[words[at]]));
    let wraps = lead.as_ref().is_some_and(|l| WRAPPERS.is_match(&l.to_ascii_lowercase()));
    let unread = lead_at.is_some_and(|at| {
        let end = if wraps { words.len() } else { at + 1 };
        words[at..end].iter().any(|&i| unread_lead(&tokens[i].raw))
    });
    let container = words.iter().any(|&i| CONTAINER_RUNNER.is_match(&name_of(&tokens[i]).to_ascii_lowercase()));
    let interpreters = words
        .iter()
        .copied()
        .filter(|&i| is_interpreter_word(&tokens[i]) || (container && is_image_word(&tokens[i].value)))
        .collect();
    let unread_image = container && words.iter().any(|&i| unread_lead(&tokens[i].raw));
    SegmentWords { lead: lead.unwrap_or_default(), unread: unread || unread_image, interpreters }
}

/// The token names an interpreter: its own name, or a node or python image word of a container segment.
pub(super) fn interpreter_at(tokens: &[Token], index: usize) -> bool {
    let token = &tokens[index];
    if is_interpreter_word(token) {
        return true;
    }
    plain_word(token) && is_image_word(&token.value) && segment_words(tokens, index).interpreters.contains(&index)
}

/// The files the segment writes: every `>` / `>>` target and, behind a `tee`, every operand.
pub(super) fn output_targets(tokens: &[Token], index: usize) -> Vec<String> {
    let mut targets = Vec::new();
    let mut tee = false;
    let mut i = segment_start(tokens, index);
    while i < tokens.len() && !is_boundary(&tokens[i]) {
        let token = &tokens[i];
        if token.kind == TokenKind::Redirect && token.op.contains('>') {
            if let Some(word) = tokens.get(i + 1).filter(|t| t.kind == TokenKind::Word) {
                targets.push(word.value.clone());
            }
        } else if plain_word(token) {
            if name_of(token).eq_ignore_ascii_case("tee") {
                tee = true;
            } else if tee && !token.value.starts_with('-') {
                targets.push(token.value.clone());
            }
        }
        i += 1;
    }
    targets
}
