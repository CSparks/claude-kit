//! Whether a repository's own config can name a program git would run (framework-drift/repo-config-check.mjs). An
//! allowlist: a key that is not named here makes the file unverified.

use std::sync::LazyLock;

use regex::Regex;

use crate::JS_SPACE;

const CORE_KEYS: [&str; 19] = [
    "repositoryformatversion", "filemode", "bare", "logallrefupdates", "symlinks", "ignorecase", "precomposeunicode", "longpaths",
    "autocrlf", "eol", "safecrlf", "worktree", "hookspath", "trustctime", "protectntfs", "protecthfs", "untrackedcache", "sparsecheckout", "sparsecheckoutcone",
];
const ALLOWED: [(&str, &[&str]); 9] = [
    ("core", &CORE_KEYS),
    ("remote", &["url", "fetch", "pushurl", "push", "tagopt", "prune"]),
    ("branch", &["remote", "merge", "rebase", "pushremote", "description", "vscode-merge-base"]),
    ("submodule", &["url", "active", "branch"]),
    ("user", &["name", "email", "signingkey"]),
    ("init", &["defaultbranch"]),
    ("pull", &["rebase", "ff"]),
    ("push", &["default", "autosetupremote"]),
    ("extensions", &["worktreeconfig", "objectformat"]),
];

/// JavaScript's `.`: Rust's also takes `\r`, U+2028 and U+2029, which would let more lines through.
const ANY: &str = r"[^\n\r\x{2028}\x{2029}]";

fn pattern(text: String) -> Regex {
    Regex::new(&text).expect("a fixed pattern")
}

static HEADER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(format!(r#"^[{JS_SPACE}]*\[[{JS_SPACE}]*([A-Za-z][A-Za-z0-9.-]*)(?:[{JS_SPACE}]+"(?:[^"\\]|\\{ANY})*")?[{JS_SPACE}]*\][{JS_SPACE}]*({ANY}*)$"#))
});
static ENTRY: LazyLock<Regex> = LazyLock::new(|| pattern(format!(r"^[{JS_SPACE}]*([A-Za-z][A-Za-z0-9-]*)[{JS_SPACE}]*(?:={ANY}*)?$")));
static COMMENT: LazyLock<Regex> = LazyLock::new(|| pattern(format!(r"^[{JS_SPACE}]*(?:[#;]{ANY}*)?$")));
static CONTINUATION: LazyLock<Regex> = LazyLock::new(|| pattern(format!(r"\\[{JS_SPACE}]*$")));

fn entry_allowed(line: &str, keys: &[&str]) -> bool {
    ENTRY.captures(line).is_some_and(|entry| keys.contains(&entry[1].to_lowercase().as_str()))
}

/// True when every key of a git config file is on the allowlist and none is an include.
pub fn inert_config(text: &str) -> bool {
    let mut keys: Option<&[&str]> = None;
    let mut lines = text.split('\n').peekable();
    while let Some(line) = lines.next() {
        // A `\r` ends a line only before a `\n`.
        let line = match lines.peek() {
            Some(_) => line.strip_suffix('\r').unwrap_or(line),
            None => line,
        };
        if CONTINUATION.is_match(line) {
            return false;
        }
        if let Some(header) = HEADER.captures(line) {
            let section = header[1].to_lowercase();
            keys = ALLOWED.iter().find(|(name, _)| *name == section).map(|(_, keys)| *keys);
            let Some(allowed) = keys else { return false };
            let rest = kit_base::jstext::trim(&header[2]);
            if !rest.is_empty() && !COMMENT.is_match(rest) && !entry_allowed(rest, allowed) {
                return false;
            }
            continue;
        }
        if COMMENT.is_match(line) {
            continue;
        }
        if !keys.is_some_and(|allowed| entry_allowed(line, allowed)) {
            return false;
        }
    }
    true
}
