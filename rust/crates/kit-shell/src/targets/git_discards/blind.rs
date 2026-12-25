//! The fallback for a command whose quoting cannot be trusted: a piece cut on every operator that runs a git call
//! outside the allow-list or one of the discards.

use std::sync::LazyLock;

use kit_base::Env;
use regex::Regex;

use super::judge::{forced, forcing_of, index_only, parse, plain_config_read, reads_or_restores_stash};
use super::lone_closed_status;
use crate::command_lead::command_name;
use crate::git_subcommand::{git_command, GitCommand};
use crate::inert::git_call_policy::{git_call_problem, GitLine};
use crate::js::SPACE_CLASS;
use crate::lead_command_walk::cleaned;
use crate::shell_segments::blind_segments;
use crate::targets::blind_printer::prints_only;
use crate::targets::pattern;

// A quoted label ("changed in git status: 3") reads here as a call of `status:`, which git can only reject or correct to
// status. It is read as status only on a line whose every git word leads status or a stash list or show.
const LABEL: &str = "status:";

static SUBSTITUTION_START: LazyLock<Regex> = LazyLock::new(|| pattern(r"[<>$]?\(|`"));
static WORD_SEPARATOR: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r#"[{SPACE_CLASS}"'`]+"#)));
static ENV_ASSIGN: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_][A-Za-z0-9_]*="));
static READ_STASH: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:list|show)(?:\)|$)"));

// A discard by sub name and flags, for a line whose structure is unknown.
fn discards_blindly(git: &GitCommand) -> bool {
    let args = git.args.as_slice();
    let parsed = parse(args, "", &[]);
    match git.sub.as_str() {
        "clean" | "pull" | "rebase" | "merge" => true,
        "rm" => forced(&parsed),
        "stash" => !reads_or_restores_stash(args),
        "config" => !plain_config_read(args),
        "reset" => parsed.has("hard"),
        "restore" => !index_only(&parse(args, "s", &["--source"])),
        "checkout" => forced(&parsed) || parsed.separated,
        sub => forcing_of(sub, &parsed).is_some_and(|(_, forces)| forces),
    }
}

fn is_git(word: &str) -> bool {
    command_name(word).eq_ignore_ascii_case("git")
}

fn only_reads(git: &GitCommand) -> bool {
    git.sub == "status"
        || lone_closed_status(git)
        || git.sub == LABEL
        || (git.sub == "stash" && READ_STASH.is_match(git.args.first().map_or("", String::as_str)))
}

fn words_of(piece: &str) -> Vec<String> {
    cleaned(&WORD_SEPARATOR.split(piece).collect::<Vec<_>>())
}

/// The piece cut at each `)`, `{` and a `}` that no path or option text follows.
fn block_parts(piece: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut from = 0;
    for (at, c) in piece.char_indices() {
        let glued = || piece[at + 1..].starts_with(|n| "\\/.,:=+@%_-".contains(n));
        if c == ')' || c == '{' || (c == '}' && !glued()) {
            parts.push(&piece[from..at]);
            from = at + 1;
        }
    }
    parts.push(&piece[from..]);
    parts
}

/// True when any piece runs a git call outside the allow-list or a discard, quoting ignored.
pub fn discards_blind(text: &str, env: &Env) -> bool {
    let segments = blind_segments(text);
    let all: Vec<&str> = segments.iter().flat_map(|s| SUBSTITUTION_START.split(&s.text)).collect();
    let pieces: Vec<Vec<String>> = all.iter().filter(|p| !prints_only(p)).map(|p| words_of(p)).collect();
    let all_reads = pieces.iter().all(|words| {
        words.iter().enumerate().all(|(at, word)| !is_git(word) || only_reads(&git_command(&words[at + 1..])))
    });
    // Each piece is judged as it stands, and again cut at each block edge before the printers are set aside: behind a
    // quote read wrong, a block can follow an `echo` in one piece.
    let cut = all.iter().flat_map(|p| block_parts(p)).filter(|p| !prints_only(p)).map(words_of);
    pieces.iter().cloned().chain(cut).any(|words| {
        let Some(at) = words.iter().position(|w| is_git(w)) else { return false };
        let mut git = git_command(&words[at + 1..]);
        if lone_closed_status(&git) || (all_reads && git.sub == LABEL) {
            git.sub = "status".to_string();
        }
        let lead: Vec<String> = words[..at]
            .iter()
            .filter(|w| ENV_ASSIGN.is_match(w) || w.starts_with('-') || command_name(w).eq_ignore_ascii_case("env"))
            .cloned()
            .collect();
        let line = GitLine { lead: &lead, raw: text, shell: "", blind: true, env };
        !git_call_problem(&git, &line).is_empty() || discards_blindly(&git)
    })
}
