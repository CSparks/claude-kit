//! The per-file test of two sessions writing one checkout (hooks/lib/session-overlap.mjs).

use std::collections::HashSet;

use kit_base::exec::git;
use kit_base::{jstext, Env};
use serde_json::Value;

use crate::checkout_holder::{Entry, Holders};
use crate::turn_state::TurnStore;

/// `authoredByOther` of hooks/lib/kit-script-writes.mjs, which lives above this crate: `(tree, file, session)`.
pub type AuthoredByOther<'a> = &'a dyn Fn(&str, &str, &str) -> bool;

#[derive(Clone, Debug)]
pub struct Overlap {
    pub holder: Entry,
    pub files: Vec<String>,
}

const MS_PER_MIN: f64 = 60_000.0;

/// Of `files`, those changed against HEAD or not tracked.
pub fn still_dirty(tree: &str, files: &[String], env: &Env) -> HashSet<String> {
    let mut out = HashSet::new();
    if files.is_empty() {
        return out;
    }
    let commands: [&[&str]; 2] = [&["diff", "--name-only", "--ignore-submodules=dirty", "HEAD", "--"], &["ls-files", "--others", "--exclude-standard", "--"]];
    for command in commands {
        let mut args = vec!["-c", "core.quotepath=off"];
        args.extend_from_slice(command);
        args.extend(files.iter().map(String::as_str));
        out.extend(git(&args, tree, env).split('\n').map(jstext::trim).filter(|l| !l.is_empty()).map(str::to_string));
    }
    out
}

/// Was the write made at `wrote_at_head` committed since; an empty head keeps the hold.
pub fn committed_since(tree: &str, file: &str, wrote_at_head: &str, env: &Env) -> bool {
    if wrote_at_head.is_empty() {
        return false;
    }
    let range = format!("{wrote_at_head}..HEAD");
    !jstext::trim(&git(&["rev-list", "-1", &range, "--", file], tree, env)).is_empty()
}

pub struct OverlapQuery<'a> {
    pub holders: &'a Holders,
    pub turns: &'a TurnStore,
    pub tree: &'a str,
    pub session: &'a str,
    pub paths: &'a [String],
    pub now_ms: i64,
    pub env: &'a Env,
    pub authored_by_other: AuthoredByOther<'a>,
}

/// Every other live session whose uncommitted files touch the paths.
pub fn overlapping_holders(query: &OverlapQuery) -> Vec<Overlap> {
    todo!()
}

/// The lines a block message prints for those sessions.
pub fn overlap_lines(found: &[Overlap], now_ms: i64) -> Vec<String> {
    let mut lines = Vec::new();
    for Overlap { holder, files } in found {
        let text = |key: &str| holder.get(key).and_then(Value::as_str).unwrap_or("");
        let beat = holder.get("beatAt").and_then(Value::as_f64).unwrap_or(f64::NAN);
        let ago = jstext::number_text(((now_ms as f64 - beat) / MS_PER_MIN + 0.5).floor());
        let origin = if text("origin").is_empty() { String::new() } else { format!(" (from {})", text("origin")) };
        lines.push(format!("  \u{2022} session {}{origin}, last write {ago} min ago, has uncommitted changes to:", text("session")));
        lines.extend(files.iter().map(|f| format!("      {f}")));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_holder_is_named_with_its_age_and_files() {
        let holder = serde_json::json!({ "session": "s2", "origin": "cli", "beatAt": 60_000 }).as_object().cloned().expect("object");
        let lines = overlap_lines(&[Overlap { holder, files: vec!["a.rs".to_string()] }], 150_000);
        assert_eq!(lines, ["  \u{2022} session s2 (from cli), last write 2 min ago, has uncommitted changes to:", "      a.rs"]);
    }

    #[test]
    fn an_empty_head_keeps_the_hold_and_no_files_ask_git_nothing() {
        let env = Env::empty(false);
        assert!(!committed_since("/nowhere", "a", "", &env));
        assert!(still_dirty("/nowhere", &[], &env).is_empty());
    }
}
