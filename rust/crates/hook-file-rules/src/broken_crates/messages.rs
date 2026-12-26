//! What each side of a broken crate is told.

use kit_base::jspath::{resolve, Style};
use kit_base::Env;
use kit_store::tickets::js_text::date_parse;
use kit_store::turn_state::TurnStore;

use super::{Marker, Markers};
use crate::crate_checks::{crate_dir_of, read_checks, unverified_crates, Uncommitted, UnverifiedQuery};
use crate::pattern::slashed;

const MS_PER_MINUTE: i64 = 60_000;
const RECENT_EDIT_MS: i64 = 30 * MS_PER_MINUTE;
const RECORDER_FRESH_MS: i64 = 12 * 60 * MS_PER_MINUTE;

/// Whole minutes since `iso`, rounded half up as `Math.round` does.
fn minutes_ago(iso: &str, now_ms: i64) -> i64 {
    let elapsed = now_ms - date_parse(iso).unwrap_or(now_ms);
    ((elapsed + MS_PER_MINUTE / 2).div_euclid(MS_PER_MINUTE)).max(0)
}

fn clock(iso: &str) -> String {
    iso.chars().skip(11).take(5).collect()
}

fn who(m: &Marker) -> String {
    if m.writer.is_empty() {
        return "unattributed (no single writer's edits are in the failing files)".to_string();
    }
    let label = if m.label.is_empty() { String::new() } else { format!("{}, ", m.label) };
    format!("{label}writer {}", m.writer)
}

fn error_of(m: &Marker) -> &str {
    if m.error.is_empty() { "an error" } else { &m.error }
}

/// What a writer whose check failed on another's crate sees.
pub fn blocked_text(markers: &[Marker], now_ms: i64) -> String {
    let lines: Vec<String> = markers
        .iter()
        .map(|m| {
            format!(
                "  {} has not compiled since {}Z ({} min): {}\n    last edited by {}; it is not your edit: tell that writer or your coordinator, and check again once it lands",
                slashed(&m.crate_dir),
                clock(&m.since),
                minutes_ago(&m.since, now_ms),
                error_of(m),
                who(m)
            )
        })
        .collect();
    lines.join("\n")
}

/// What the writer that left the crate broken sees.
pub fn culprit_text(markers: &[Marker], now_ms: i64) -> String {
    let mut lines = vec!["A crate you edited last does not compile, and every other writer's cargo check and launch check fails on it (KIT-T1245):".to_string()];
    lines.extend(markers.iter().map(|m| {
        let checker = m.checker.as_deref().filter(|c| !c.is_empty() && *c != m.writer);
        let by = checker.map_or_else(String::new, |c| format!("; the check that failed was run by writer {c}, which only reports it"));
        format!(
            "  {}: {} (not compiling since {}Z, {} min{by})",
            slashed(&m.crate_dir),
            error_of(m),
            clock(&m.since),
            minutes_ago(&m.since, now_ms)
        )
    }));
    lines.push("Fix it before any other work. If an edit of yours is refused by another writer's running build, run the `builds --wait` the refusal names and land it at once.".to_string());
    lines.join("\n")
}

fn same_crate(a: &str, b: &str) -> bool {
    slashed(a).to_lowercase() == slashed(b).to_lowercase()
}

/// True when `writer` last edited the crate of `file` and a failed check marked it broken: its edit repairs it, so a
/// build hold must not refuse it.
pub fn repairs_own_broken_crate(markers: &Markers, file: &str, writer: &str, cwd: &str, now_ms: i64) -> bool {
    let crate_dir = crate_dir_of(&resolve(Style::native(), cwd, &[file]));
    !crate_dir.is_empty()
        && !writer.is_empty()
        && markers.read(now_ms).iter().any(|m| same_crate(&m.crate_dir, &crate_dir) && m.writer == writer)
}

pub struct LeftBroken<'a> {
    pub tree: &'a str,
    pub checks_root: &'a str,
    pub file: &'a str,
    pub writer: &'a str,
    pub not_after: i64,
    pub cwd: &'a str,
    pub now_ms: i64,
}

/// The lines for a refused edit naming every crate the writer marked broken, or edited in the last half hour and left
/// unchecked (only while some writer's check was recorded in the last twelve hours).
pub fn left_broken_note(markers: &Markers, turns: &TurnStore, query: &LeftBroken, env: &Env) -> Vec<String> {
    if query.writer.is_empty() {
        return Vec::new();
    }
    let mut crates: Vec<(String, String)> = Vec::new();
    for m in markers.read(query.now_ms).iter().filter(|m| m.writer == query.writer) {
        let key = slashed(&m.crate_dir).to_lowercase();
        let state = format!("does not compile ({})", m.error);
        match crates.iter_mut().find(|(dir, _)| *dir == key) {
            Some(known) => known.1 = state,
            None => crates.push((key, state)),
        }
    }
    let checks = read_checks(turns, query.checks_root, env);
    // Without a recent record from any writer the recorder is not running, and "unchecked" proves nothing.
    if checks.iter().any(|c| query.now_ms - c.ts < RECORDER_FRESH_MS) {
        let trees = [query.tree.to_string()];
        let asked = UnverifiedQuery {
            uncommitted: Uncommitted::Index,
            trees: &trees,
            writer: query.writer,
            checks: &checks,
            not_after: query.not_after,
            since: query.now_ms - RECENT_EDIT_MS,
        };
        for u in unverified_crates(turns, &asked, env) {
            if !crates.iter().any(|(dir, _)| *dir == u.crate_dir) {
                let state = if u.failed { "FAILED your last cargo check" } else { "has edits of yours no cargo check has covered" };
                crates.push((u.crate_dir, state.to_string()));
            }
        }
    }
    if crates.is_empty() {
        return Vec::new();
    }
    let here = crate_dir_of(&resolve(Style::native(), query.cwd, &[query.file]));
    let mut lines: Vec<String> = crates
        .iter()
        .map(|(dir, state)| {
            let this = if !here.is_empty() && same_crate(&here, dir) { " (the crate of this edit)" } else { "" };
            format!("  YOUR CRATE IS LEFT HALF EDITED: {dir}{this} {state}; every other writer's check of it fails until your change is whole.")
        })
        .collect();
    lines.push("  This refused edit may be the one that completes your change: wait once as below, retry at once, and do nothing else meanwhile.".to_string());
    lines
}
