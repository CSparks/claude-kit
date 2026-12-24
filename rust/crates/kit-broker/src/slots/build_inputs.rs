//! The `include!("…")` targets of a checkout: Rust code under another extension, so build inputs beside the globs
//! (scripts/broker/build-inputs.mjs).

use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_shell::js::SPACE_CLASS;
use regex::Regex;

use super::git::git;

static INCLUDE: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    Regex::new(&format!(r#"(?-u:\b)include![{s}]*\([{s}]*"([^"]+)"[{s}]*\)"#)).expect("fixed pattern")
});
static GREP_LINE: LazyLock<Regex> = LazyLock::new(|| {
    let dot = r"[^\n\r\x{2028}\x{2029}]";
    Regex::new(&format!(r"^({dot}*?):[0-9]+:({dot}*)$")).expect("fixed pattern")
});

/// Repo-relative paths of the `include!()` targets, each once.
pub fn include_targets(cwd: &str, env: &Env) -> Vec<String> {
    let found = git(&["grep", "-I", "-n", "-E", "include![[:space:]]*[(]", "--", "*.rs"], cwd, env);
    if found.code != 0 {
        return Vec::new();
    }
    targets_of(&found.out)
}

pub(crate) fn targets_of(grep_out: &str) -> Vec<String> {
    let mut targets: Vec<String> = Vec::new();
    for line in grep_out.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)) {
        let Some(at) = GREP_LINE.captures(line) else { continue };
        for found in INCLUDE.captures_iter(&at[2]) {
            let dir = jspath::dirname(Style::Posix, &at[1]);
            let target = jspath::normalize(Style::Posix, &jspath::join(Style::Posix, &[&dir, &found[1]]));
            if !targets.contains(&target) {
                targets.push(target);
            }
        }
    }
    targets
}
