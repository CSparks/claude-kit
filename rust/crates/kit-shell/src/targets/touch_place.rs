//! Whether a `touch` runs where the source-write gate checks it exists: every segment up to it runs unconditionally and
//! changes nothing but the directory, by a `cd <one plain literal>` that exists under the directory reached so far.

use std::sync::LazyLock;

use kit_base::jspath::{resolve, Style};
use kit_base::Env;
use regex::Regex;

use super::shell_copy_target::{is_option, tokenize};
use super::{ascii_any_case, pattern};
use crate::js::{self, SPACE_CLASS};
use crate::shell_cwd::{command_cwd, is_directory};
use crate::shell_segments::{cd_target, to_path, Segment};

const PRELUDE_LEADERS: [&str; 8] = ["cd", "echo", "true", "pwd", "ls", "dir", "get-childitem", "touch"];
const CD_RESOLUTION_NAMES: [&str; 4] = ["cdpath", "home", "oldpwd", "pwd"];
const UNCONDITIONAL: [&str; 3] = ["start", ";", "&&"];
const DIRECTORY_CHANGERS: &str = "cd|chdir|pushd|popd|set-location|sl";

static BARE_ASSIGNMENT: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"^([A-Za-z_][A-Za-z0-9_]*)=[^{SPACE_CLASS}$`(){{}}<>|&;]*$")));
static EVALUATING: LazyLock<Regex> = LazyLock::new(|| pattern(r"[$`(){}]"));
static DIRECTORY_CHANGE: LazyLock<Regex> = LazyLock::new(|| {
    let names = ascii_any_case(DIRECTORY_CHANGERS);
    pattern(&format!(r"^[{SPACE_CLASS}]*(?:{names})(?:$|[^A-Za-z0-9_.-])"))
});
static CD_LEADER: LazyLock<Regex> = LazyLock::new(|| pattern(&format!("^(?:{})$", ascii_any_case(DIRECTORY_CHANGERS))));
static CD_ARGUMENT: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"(?s)^cd[{SPACE_CLASS}]+([^{SPACE_CLASS}].*)$")));
static DRIVE_RELATIVE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z]:(?:$|[^\\/])"));
static PARENT_SEGMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[\\/])\.\.(?:[\\/]|$)"));
static EXPLICIT_PATH: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:\.[\\/]|[\\/]|[A-Za-z]:)"));

fn first_word(text: &str) -> &str {
    text.split(js::is_space).next().unwrap_or("")
}

fn is_prelude(text: &str) -> bool {
    if text.is_empty() || EVALUATING.is_match(text) {
        return false;
    }
    if let Some(assignment) = BARE_ASSIGNMENT.captures(text) {
        let name = assignment.get(1).map_or("", |m| m.as_str());
        return !CD_RESOLUTION_NAMES.iter().any(|n| name.eq_ignore_ascii_case(n));
    }
    PRELUDE_LEADERS.iter().any(|leader| first_word(text).to_lowercase() == *leader)
}

// The directory `text` moves to from `cwd` when it is `cd <one plain literal>` naming an existing directory.
fn followed_cd(text: &str, cwd: &str, env: &Env) -> Option<String> {
    let argument = CD_ARGUMENT.captures(text)?.get(1)?.as_str();
    if argument.contains(['<', '>']) {
        return None;
    }
    let mut literal = None;
    for powershell in [false, true] {
        let (tokens, open) = tokenize(argument, powershell);
        let [token] = tokens.as_slice() else { return None };
        if open || token.impure || token.v.is_empty() || is_option(token) {
            return None;
        }
        literal.get_or_insert_with(|| token.v.clone());
    }
    let target = cd_target(text, env);
    if target != to_path(&literal?, env) || DRIVE_RELATIVE.is_match(&target) || PARENT_SEGMENT.is_match(&target) {
        return None;
    }
    if env.non_empty("CDPATH").is_some() && !EXPLICIT_PATH.is_match(&target) {
        return None;
    }
    let next = resolve(Style::native(), cwd, &[&target]);
    is_directory(&next).then_some(next)
}

/// Whether the `touch` in segment `at` of `parts` runs in the directory the gate reads; `raw` is the whole command line
/// and `start` the directory it starts in.
pub fn touch_place_known(parts: &[Segment], at: usize, raw: &str, start: &str, env: &Env) -> bool {
    let upto = (at + 1).min(parts.len());
    if !parts[..upto].iter().all(|p| UNCONDITIONAL.contains(&p.after)) {
        return false;
    }
    if parts[upto..].iter().any(|p| DIRECTORY_CHANGE.is_match(&p.text)) {
        return false;
    }
    let mut cwd = start.to_string();
    for part in &parts[..at.min(parts.len())] {
        let text = js::trim(&part.text);
        if !is_prelude(text) {
            return false;
        }
        if !CD_LEADER.is_match(first_word(text)) {
            continue;
        }
        let Some(next) = followed_cd(text, &cwd, env) else { return false };
        cwd = next;
    }
    let style = Style::native();
    resolve(style, &command_cwd(raw, start, None, "", env), &[]) == resolve(style, &cwd, &[])
}
