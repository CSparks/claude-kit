//! What git says about the files the landed commits changed (hooks/lib/changed-members.mjs, shared-file-evidence.mjs,
//! version-bump-only.mjs). Each question is one git call for every file or ticket it is about.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

use hook_core::Call;
use hook_reply_rules::landed_commits::Commit;
use kit_base::exec::{git, git_try};
use regex::Regex;

/// A file cited by this many tickets in its recent history says nothing about which of them a change concerns.
const HUB_TICKETS: usize = 8;
/// The commits of a file that count as its recent history.
const HISTORY_SCAN: usize = 200;
const COMMIT_START: char = '\x1e';
const MESSAGE_END: char = '\x1f';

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

/// The message and the changed paths of each commit a `git log` with these arguments lists, newest first.
fn history(call: &Call, root: &str, narrowed: &[&str], paths: &[&str]) -> Vec<(String, Vec<String>)> {
    let format = format!("--format={COMMIT_START}%B{MESSAGE_END}");
    let args = [&["log", "--no-renames", "--name-only", &format][..], narrowed, &["--"], paths].concat();
    let log = git(&args, root, &call.env);
    let commits = log.split(COMMIT_START).filter_map(|chunk| chunk.split_once(MESSAGE_END));
    let names = |text: &str| text.lines().map(str::trim).filter(|n| !n.is_empty()).map(str::to_string).collect();
    commits.map(|(message, files)| (message.to_string(), names(files))).collect()
}

/// Those of `paths` whose recent history cites many tickets.
pub fn hubs(call: &Call, root: &str, paths: &[&str]) -> HashSet<String> {
    if paths.is_empty() {
        return HashSet::new();
    }
    let log = history(call, root, &[], paths);
    let is_hub = |path: &&&str| {
        let recent = log.iter().filter(|(_, files)| files.iter().any(|file| file == **path)).take(HISTORY_SCAN);
        recent.flat_map(|(message, _)| tokens(message).filter(|t| is_ticket_id(t))).collect::<BTreeSet<_>>().len() >= HUB_TICKETS
    };
    paths.iter().filter(is_hub).map(|path| path.to_string()).collect()
}

/// For each ticket id the files changed by the commits that cite it; an id with no landed work has none.
pub fn own_paths<'a>(call: &Call, root: &str, ids: &[&'a str]) -> HashMap<&'a str, BTreeSet<String>> {
    let greps: Vec<String> = ids.iter().filter(|id| !id.is_empty()).map(|id| format!("--grep={id}")).collect();
    if greps.is_empty() {
        return HashMap::new();
    }
    let narrowed: Vec<&str> = std::iter::once("--fixed-strings").chain(greps.iter().map(String::as_str)).collect();
    let log = history(call, root, &narrowed, &[]);
    let files_of = |id: &str| log.iter().filter(|(message, _)| cites(message, id)).flat_map(|(_, files)| files.iter().cloned()).collect();
    ids.iter().filter(|id| !id.is_empty()).map(|id| (*id, files_of(id))).collect()
}

/// The patches of the landed commits to some files, with no context lines.
pub struct Patches {
    /// By commit and path. `None` when git failed.
    by_file: Option<HashMap<(String, String), String>>,
}

impl Patches {
    pub fn of(call: &Call, root: &str, landed: &[Commit], paths: &[&str]) -> Patches {
        let shas: Vec<&str> = landed.iter().filter(|c| c.files.iter().any(|f| paths.contains(&f.as_str()))).map(|c| c.sha.as_str()).collect();
        if shas.is_empty() {
            return Patches { by_file: Some(HashMap::new()) };
        }
        let format = format!("--format={COMMIT_START}%H");
        let plain = ["-c", "diff.noprefix=false", "-c", "diff.mnemonicPrefix=false", "show", "--no-color", "--no-ext-diff", "--no-textconv"];
        let args = [&plain[..], &["--no-renames", "--no-diff-merges", "-U0", &format], &shas, &["--"], paths].concat();
        let shown = git_try(&args, root, &call.env);
        let by_file = shown.ok.then(|| {
            let mut found = HashMap::new();
            for commit in shown.out.split(COMMIT_START) {
                let (sha, patch) = commit.split_once('\n').unwrap_or((commit, ""));
                for part in format!("\n{patch}").split("\ndiff --git ").skip(1) {
                    let path = paths.iter().find(|path| part.lines().next() == Some(&format!("a/{path} b/{path}")));
                    found.extend(path.map(|path| ((sha.to_string(), path.to_string()), part.to_string())));
                }
            }
            found
        });
        Patches { by_file }
    }

    /// `None` when git could not say.
    fn to<'a>(&'a self, path: &'a str) -> Option<impl Iterator<Item = &'a String>> {
        Some(self.by_file.as_ref()?.iter().filter(move |((_, file), _)| file == path).map(|(_, diff)| diff))
    }

    /// True when a commit changed a line that names one of `members`, or one inside its body. Any doubt answers true.
    pub fn change_member(&self, path: &str, members: &BTreeSet<String>) -> bool {
        let diffs: Vec<&String> = self.to(path).into_iter().flatten().collect();
        diffs.is_empty() || diffs.into_iter().any(|diff| {
            let texts = hunk_texts(diff);
            let whole_file = diff.split('\n').any(|l| l.starts_with("new file mode") || l.starts_with("deleted file mode"));
            texts.is_empty()
                || whole_file
                || texts.iter().any(|text| text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|word| members.contains(word)))
        })
    }

    /// True when every line the commits changed in `path` is one integer version constant with a new value.
    pub fn only_bump_a_version(&self, path: &str) -> bool {
        let Some(diffs) = self.to(path) else { return false };
        let mut touched = false;
        for diff in diffs {
            let lines: Vec<&str> = diff.split('\n').collect();
            let Some(start) = lines.iter().position(|l| l.starts_with("@@")) else { return false };
            let body = |sign: char| lines[start..].iter().filter_map(|l| l.strip_prefix(sign)).collect::<Vec<_>>();
            let (removed, added) = (body('-'), body('+'));
            if removed.is_empty() || removed.len() != added.len() || !removed.iter().zip(&added).all(|(old, new)| is_bump(old, new)) {
                return false;
            }
            touched = true;
        }
        touched
    }
}

fn is_bump(old: &str, new: &str) -> bool {
    static CONSTANT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\s*(?:[0-9A-Za-z_()]+\s+)*?(?:const|static|constexpr|final)\s+(?:[0-9A-Za-z_:<>]+\s+)*?([A-Z][A-Z0-9_]*)\s*(?::\s*[0-9A-Za-z_<>]+)?\s*=\s*([0-9]+)\s*;?\s*$")
            .expect("a fixed pattern")
    });
    let (Some(before), Some(after)) = (CONSTANT.captures(old), CONSTANT.captures(new)) else { return false };
    let versioned = ["GENERATION", "VERSION", "REVISION", "SCHEMA"].contains(&before[1].rsplit('_').next().unwrap_or(""));
    before[1] == after[1] && versioned && before[2] != after[2]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_to_ask_about_starts_no_git() {
        let mut call = hook_core::testing::TestCall::new(serde_json::json!({ "hook_event_name": "Stop" })).build();
        call.env = call.env.for_event();
        assert!(own_paths(&call, ".", &[""]).is_empty() && hubs(&call, ".", &[]).is_empty());
        assert!(!Patches::of(&call, ".", &[], &["a.rs"]).only_bump_a_version("a.rs"));
        assert_eq!(call.env.starts(), 0);
    }
}
