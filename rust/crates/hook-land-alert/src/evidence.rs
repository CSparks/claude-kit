//! What git says about a file the landed commits changed (hooks/lib/changed-members.mjs, shared-file-evidence.mjs,
//! version-bump-only.mjs).

use std::collections::{BTreeSet, HashMap};

use hook_core::Call;
use kit_base::exec::git;
use regex::Regex;

/// A file cited by this many tickets in its recent history says nothing about which of them a change concerns.
const HUB_TICKETS: usize = 8;
const HISTORY_SCAN: &str = "--max-count=200";
const COMMIT_START: char = '\x1e';
const MESSAGE_END: char = '\x1f';

fn run(call: &Call, root: &str, args: &[&str]) -> String {
    git(args, root, &call.env)
}

/// The non-empty lines of a git answer, trimmed.
pub fn lines_of(call: &Call, root: &str, args: &[&str]) -> Vec<String> {
    run(call, root, args).split('\n').map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

/// The words of a text, a hyphen being part of a word.
fn tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).filter(|t| !t.is_empty())
}

pub fn cites(text: &str, id: &str) -> bool {
    tokens(text).any(|token| token == id)
}

/// `KIT-T12` or `KIT-D3`.
fn is_ticket_id(token: &str) -> bool {
    let Some((key, number)) = token.split_once('-') else { return false };
    key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key.chars().all(|c| c.is_ascii_alphanumeric())
        && number.strip_prefix(['D', 'T']).is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

#[derive(Default)]
pub struct Hubs(HashMap<String, bool>);

impl Hubs {
    pub fn is_hub(&mut self, call: &Call, root: &str, path: &str) -> bool {
        *self.0.entry(path.to_string()).or_insert_with(|| {
            let format = format!("--format=%B{COMMIT_START}");
            let messages = run(call, root, &["log", HISTORY_SCAN, &format, "--", path]);
            tokens(&messages).filter(|t| is_ticket_id(t)).collect::<BTreeSet<_>>().len() >= HUB_TICKETS
        })
    }
}

/// The files changed by the commits that cite the bug's id; none when it has no id or no landed work.
pub fn own_paths(call: &Call, root: &str, id: &str) -> BTreeSet<String> {
    if id.is_empty() {
        return BTreeSet::new();
    }
    let grep = format!("--grep={id}");
    let format = format!("--format={COMMIT_START}%B{MESSAGE_END}");
    let log = run(call, root, &["log", "--fixed-strings", &grep, "--name-only", &format]);
    let mut own = BTreeSet::new();
    for chunk in log.split(COMMIT_START) {
        let (message, names) = chunk.split_once(MESSAGE_END).unwrap_or((chunk, ""));
        if cites(message, id) {
            own.extend(names.split('\n').map(str::trim).filter(|n| !n.is_empty()).map(str::to_string));
        }
    }
    own
}

fn patch(call: &Call, root: &str, sha: &str, path: &str) -> Option<String> {
    let base = ["diff-tree", "--no-renames", "--no-commit-id", "-r", "--root"];
    let names = run(call, root, &[&base[..], &["--name-only", sha, "--", path]].concat());
    (!names.trim().is_empty()).then(|| run(call, root, &[&base[..], &["-p", "-U0", sha, "--", path]].concat()))
}

/// The changed lines of a patch and the function each hunk sits in.
fn hunk_texts(diff: &str) -> Vec<&str> {
    let mut texts = Vec::new();
    for line in diff.split('\n') {
        match line.strip_prefix("@@").and_then(|rest| rest.split_once("@@")) {
            Some((_, context)) => texts.push(context),
            None if !texts.is_empty() && (line.starts_with('+') || line.starts_with('-')) => texts.push(&line[1..]),
            None => {}
        }
    }
    texts
}

/// True when a commit changed a line that names one of `members`, or one inside its body. Any doubt answers true.
pub fn changes_member(call: &Call, root: &str, shas: &[&str], path: &str, members: &BTreeSet<&str>) -> bool {
    shas.iter().any(|sha| {
        let Some(diff) = patch(call, root, sha, path) else { return false };
        let texts = hunk_texts(&diff);
        let whole_file = diff.split('\n').any(|l| l.starts_with("new file mode") || l.starts_with("deleted file mode"));
        texts.is_empty()
            || whole_file
            || texts.iter().any(|text| text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|word| members.contains(word)))
    })
}

/// True when every line the commits changed in `path` is one integer version constant with a new value.
pub fn version_bump_only(call: &Call, root: &str, shas: &[&str], path: &str) -> bool {
    let constant = Regex::new(r"^\s*(?:[0-9A-Za-z_()]+\s+)*?(?:const|static|constexpr|final)\s+(?:[0-9A-Za-z_:<>]+\s+)*?([A-Z][A-Z0-9_]*)\s*(?::\s*[0-9A-Za-z_<>]+)?\s*=\s*([0-9]+)\s*;?\s*$");
    let Ok(constant) = constant else { return false };
    let bumped = |old: &str, new: &str| {
        let (Some(before), Some(after)) = (constant.captures(old), constant.captures(new)) else { return false };
        let versioned = ["GENERATION", "VERSION", "REVISION", "SCHEMA"].contains(&before[1].rsplit('_').next().unwrap_or(""));
        before[1] == after[1] && versioned && before[2] != after[2]
    };
    let mut touched = false;
    for sha in shas {
        let Some(diff) = patch(call, root, sha, path) else { continue };
        let lines: Vec<&str> = diff.split('\n').collect();
        let Some(start) = lines.iter().position(|l| l.starts_with("@@")) else { return false };
        let body = |sign: char| lines[start..].iter().filter_map(|l| l.strip_prefix(sign)).collect::<Vec<_>>();
        let (removed, added) = (body('-'), body('+'));
        if removed.is_empty() || removed.len() != added.len() || !removed.iter().zip(&added).all(|(old, new)| bumped(old, new)) {
            return false;
        }
        touched = true;
    }
    touched
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_bug_without_an_id_searches_no_history() {
        let mut call = hook_core::testing::TestCall::new(serde_json::json!({ "hook_event_name": "Stop" })).build();
        call.env = call.env.for_event();
        assert!(super::own_paths(&call, ".", "").is_empty());
        assert_eq!(call.env.starts(), 0);
    }
}
