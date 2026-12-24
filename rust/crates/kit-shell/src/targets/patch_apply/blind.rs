//! The fallback for a command whose quoting cannot be trusted: a piece cut on every operator that is led by an applier.

use std::sync::LazyLock;

use regex::Regex;

use super::is_applier;
use crate::command_lead::{command_name, lead_index, WalkOptions};
use crate::git_subcommand::git_command;
use crate::js::SPACE_CLASS;
use crate::lead_command_walk::{cleaned, MAX_NESTING};
use crate::runner_texts::runner_texts;
use crate::shell_segments::blind_segments;
use crate::targets::blind_printer::prints_only;
use crate::targets::pattern;

const BLIND_REPORT_FLAGS: [&str; 4] = ["--check", "--stat", "--numstat", "--summary"];
const REPORT_COMPANIONS: [&str; 5] = ["-v", "--verbose", "-q", "--quiet", "-z"];

static BLIND_SEPARATOR: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r#"[{SPACE_CLASS}"'`]+"#)));
static SUBSTITUTION_START: LazyLock<Regex> = LazyLock::new(|| pattern(r"[<>$]?\(|`"));
static STRIP_COUNT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-p[0-9]+$"));

fn blind_words(text: &str) -> Vec<String> {
    cleaned(&BLIND_SEPARATOR.split(text).collect::<Vec<_>>())
}

// A `git apply` whose every flag is a report flag, a companion that only changes the report, or `-p<n>` applies nothing:
// the one form a line of untrusted quoting may carry.
fn reports_only(rest: &[String]) -> bool {
    let git = git_command(rest);
    let flags: Vec<&str> = git.args.iter().map(String::as_str).filter(|a| a.starts_with('-') && *a != "-").collect();
    git.sub == "apply"
        && flags.iter().any(|f| BLIND_REPORT_FLAGS.contains(f))
        && flags.iter().all(|f| BLIND_REPORT_FLAGS.contains(f) || REPORT_COMPANIONS.contains(f) || STRIP_COUNT.is_match(f))
}

fn blind_applier(name: &str, rest: &[String]) -> bool {
    is_applier(name, rest) && !(name.eq_ignore_ascii_case("git") && reports_only(rest))
}

fn leads_command(name: &str, rest: &[String]) -> bool {
    is_applier(name, rest) || !runner_texts(name, rest, "", true).is_empty()
}

fn piece_applies(piece: &str, depth: usize) -> bool {
    if prints_only(piece) {
        return false;
    }
    let words = blind_words(piece);
    let git_at = |(i, w): (usize, &String)| command_name(w).eq_ignore_ascii_case("git") && blind_applier("git", &words[i + 1..]);
    if words.iter().enumerate().any(git_at) {
        return true;
    }
    let Some(at) = lead_index(&words, leads_command, &WalkOptions::default()) else { return false };
    let name = command_name(&words[at]);
    let rest = &words[at + 1..];
    if is_applier(&name, rest) {
        return blind_applier(&name, rest);
    }
    depth < MAX_NESTING && runner_texts(&name, rest, "", true).iter().any(|run| applies(&run.text, depth + 1))
}

fn applies(text: &str, depth: usize) -> bool {
    blind_segments(text)
        .iter()
        .any(|segment| SUBSTITUTION_START.split(&segment.text).any(|piece| piece_applies(piece, depth)))
}

/// True when some piece of `text`, cut on every operator whatever the quoting, runs `git apply` or `git am` anywhere in
/// it, or is led by `patch` or by a shell whose command string is. A reader of the word leads no applier.
pub fn applies_patch(text: &str) -> bool {
    applies(text, 0)
}
