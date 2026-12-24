//! Whether a changed source file is wholly the work of Codex patches logged during a shell call
//! (hooks/lib/codex-writes.mjs): undoing them, newest first, gives the file as it was before the call. The proof is by
//! content alone, so a change the call also made leaves a difference.

use std::sync::LazyLock;

use kit_base::exec::git_try;
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::Env;
use kit_shell::inert::guard::relative;
use kit_shell::judges::shell_snapshot::GONE;
use kit_store::tool_writes::hash_of;
use regex::Regex;
use serde_json::Value;

use crate::codex_rollouts::{Change, Rollouts};

/// The wait for a record stays inside the hook's own time limit.
pub const CODEX_SETTLE_MAX_MS: u64 = 8000;
pub const CODEX_POLL_MS: u64 = 500;
const OPEN_CALL_LEAD_MS: i64 = 60_000;
const BLOB_MAX_BYTES: usize = 1 << 20;

static SIGNATURE_HASH: LazyLock<Regex> = LazyLock::new(|| Regex::new("^[0-9]+:([0-9a-f]{40})$").expect("a fixed pattern"));
static HUNK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^@@ -[0-9]+(?:,([0-9]+))? \+([0-9]+)(?:,([0-9]+))? @@").expect("a fixed pattern"));

/// What the call's snapshot says of the file: `signature` is its entry, None when it was clean at `head`.
pub struct Before<'a> {
    pub since: i64,
    pub signature: Option<&'a Value>,
    pub head: &'a str,
}

enum State {
    Absent,
    Text(String),
    Hash(String),
}

fn to_lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn bare(text: &str) -> String {
    let lf = to_lf(text);
    lf.strip_suffix('\n').map(str::to_string).unwrap_or(lf)
}

/// "" for a path that cannot be resolved, and for a network or device path a rollout names, which is never opened.
fn real(path: &str) -> String {
    if !is_local(path, Style::native()) {
        return String::new();
    }
    jspath::realpath(path).unwrap_or_default()
}

fn same_file(a: &str, b: &str) -> bool {
    let style = Style::native();
    if jspath::basename(style, a).to_lowercase() != jspath::basename(style, b).to_lowercase() {
        return false;
    }
    let held = real(a);
    !held.is_empty() && relative(&held, &real(b)).is_empty()
}

/// The file as it was before the call: absent, its committed text, or the hash the snapshot took; None when unknown.
fn state_before(root: &str, rel: &str, before: &Before, env: &Env) -> Option<State> {
    if let Some(signature) = before.signature {
        let text = signature.as_str().unwrap_or("");
        if text == GONE {
            return Some(State::Absent);
        }
        return SIGNATURE_HASH.captures(text).map(|found| State::Hash(found[1].to_string()));
    }
    // Git failing to answer is unknown, never "absent": an absent file would let a patch that adds it account for it.
    let listed = git_try(&["ls-tree", "-z", before.head, "--", rel], root, env);
    if !listed.ok {
        return None;
    }
    if listed.out.is_empty() {
        return Some(State::Absent);
    }
    let blob = git_try(&["cat-file", "blob", &format!("{}:{rel}", before.head)], root, env);
    if !blob.ok {
        return None;
    }
    Some(if blob.out.len() <= BLOB_MAX_BYTES { State::Text(blob.out) } else { State::Absent })
}

/// Git and the patch tool may each end lines and files differently, so every ending of the same lines is the same file.
fn matches(text: &str, state: &State) -> bool {
    match state {
        State::Absent => false,
        State::Text(held) => bare(text) == bare(held),
        State::Hash(hash) => [text.to_string(), bare(text), format!("{}\n", bare(text))]
            .iter()
            .any(|t| hash_of(t.as_bytes()) == *hash || hash_of(t.replace('\n', "\r\n").as_bytes()) == *hash),
    }
}

#[derive(Default)]
struct Hunk<'a> {
    old_count: usize,
    start: usize,
    new_count: usize,
    old: Vec<&'a str>,
    made: Vec<&'a str>,
}

/// The hunks of a unified diff, each with the lines it replaced and the lines it made; none when a line precedes a header.
fn hunks_of(diff: &str) -> Vec<Hunk<'_>> {
    let mut hunks: Vec<Hunk> = Vec::new();
    for line in diff.strip_suffix('\n').unwrap_or(diff).split('\n') {
        if let Some(header) = HUNK.captures(line) {
            let number = |at: usize| header.get(at).map_or(1, |m| m.as_str().parse().unwrap_or(usize::MAX));
            hunks.push(Hunk { old_count: number(1), start: number(2), new_count: number(3), ..Hunk::default() });
            continue;
        }
        if line.starts_with('\\') {
            continue;
        }
        let Some(hunk) = hunks.last_mut() else { return Vec::new() };
        let mut chars = line.chars();
        let mark = chars.next();
        if mark != Some('+') {
            hunk.old.push(chars.as_str());
        }
        if mark != Some('-') {
            hunk.made.push(chars.as_str());
        }
    }
    hunks
}

/// The text before the patch, or None when the patched lines are not where the patch left them.
fn undo(text: &str, diff: &str) -> Option<String> {
    let diff = to_lf(diff);
    let hunks = hunks_of(&diff);
    if hunks.is_empty() {
        return None;
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    for hunk in hunks.iter().rev() {
        if hunk.old.len() != hunk.old_count || hunk.made.len() != hunk.new_count {
            return None;
        }
        let at = if hunk.new_count == 0 { hunk.start } else { hunk.start.checked_sub(1)? };
        let at = at.min(lines.len());
        if !hunk.made.iter().enumerate().all(|(i, line)| lines.get(at + i) == Some(line)) {
            return None;
        }
        let end = at.saturating_add(hunk.new_count).min(lines.len());
        lines.splice(at..end, hunk.old.iter().copied());
    }
    Some(lines.join("\n"))
}

fn accounted(current: String, changes: &[Change], state: &State) -> bool {
    let mut text = current;
    for change in changes {
        if change.moved {
            return false;
        }
        if change.kind == "add" {
            let content = match &change.content {
                None => "",
                Some(Value::String(content)) => content,
                Some(_) => return false,
            };
            return matches!(state, State::Absent) && bare(content) == bare(&text);
        }
        let Some(undone) = change.diff.as_deref().and_then(|diff| undo(&text, diff)) else { return false };
        text = undone;
        if matches(&text, state) {
            return true;
        }
    }
    false
}

/// True when undoing the logged patches of `rel` gives the file as it was before the call.
pub fn codex_accounts(rollouts: &Rollouts, root: &str, rel: &str, before: &Before, env: &Env) -> bool {
    let file = jspath::join(Style::native(), &[root, rel]);
    // Newest first: each session logs oldest first, so reversing before the stable sort orders patches of one instant.
    let mut changes: Vec<Change> = rollouts
        .sessions(before.since)
        .iter()
        .flat_map(|session| session.changes.iter())
        .filter(|c| c.at.is_some_and(|at| at >= before.since) && same_file(&c.path, &file))
        .cloned()
        .collect();
    changes.reverse();
    changes.sort_by_key(|c| std::cmp::Reverse(c.at));
    if changes.is_empty() || !std::fs::metadata(&file).is_ok_and(|meta| meta.len() <= BLOB_MAX_BYTES as u64) {
        return false;
    }
    let Some(state) = state_before(root, rel, before, env) else { return false };
    std::fs::read(&file).is_ok_and(|bytes| accounted(to_lf(&String::from_utf8_lossy(&bytes)), &changes, &state))
}

fn works_in(cwd: &str, root: &str) -> bool {
    let at = real(cwd);
    if at.is_empty() {
        return false;
    }
    let inside = relative(&real(root), &at);
    let outside = inside == ".." || inside.starts_with("../") || inside.starts_with("..\\");
    !outside && !jspath::is_absolute(Style::native(), &inside)
}

/// True when a Codex session working in `root` has a tool call open: its patch is not logged yet.
pub fn codex_busy(rollouts: &Rollouts, root: &str, since_ms: i64) -> bool {
    rollouts.sessions(since_ms - OPEN_CALL_LEAD_MS).iter().any(|s| s.open && works_in(&s.cwd, root))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_is_undone_only_where_it_left_its_lines() {
        let diff = "@@ -1,2 +1,2 @@\n a\n-b\n+c\n";
        assert_eq!(undo("a\nc\nd\n", diff).as_deref(), Some("a\nb\nd\n"));
        assert_eq!(undo("a\nz\n", diff), None);
        assert_eq!(undo("a\nc\n", "a\n@@ -1 +1 @@\n"), None);
        assert_eq!(undo("x\n", "@@ -0,0 +0,1 @@\n+x\n"), None);
        assert_eq!(undo("k\n", "@@ -2,1 +1,0 @@\n-gone\n").as_deref(), Some("k\ngone\n"));
    }

    #[test]
    fn any_line_ending_of_the_same_lines_matches() {
        let state = State::Hash(hash_of(b"a\r\nb\r\n"));
        assert!(matches("a\nb", &state));
        assert!(!matches("a\nc", &state));
        assert!(!matches("a\nb", &State::Absent));
    }
}
