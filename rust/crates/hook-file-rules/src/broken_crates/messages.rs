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
const ORDER: &str = "A batch of edits can be cut off part way. To rename, reshape or change the signature of something shared, add the new one beside the old, move the users, then drop the old one.";

/// Whole minutes since `iso`, rounded half up as `Math.round` does.
fn minutes_ago(iso: &str, now_ms: i64) -> i64 {
    let elapsed = now_ms - date_parse(iso).unwrap_or(now_ms);
    ((elapsed + MS_PER_MINUTE / 2).div_euclid(MS_PER_MINUTE)).max(0)
}

fn clock(iso: &str) -> String {
    iso.chars().skip(11).take(5).collect()
}

fn writers(ids: &[String]) -> String {
    ids.iter().map(|id| format!("writer {id}")).collect::<Vec<_>>().join(", ")
}

fn who(m: &Marker) -> String {
    if !m.editors.is_empty() {
        return format!("the failing file was edited by {}", writers(&m.editors));
    }
    if !m.candidates.is_empty() {
        return format!("which edit broke it cannot be told; it was edited by {}", writers(&m.candidates));
    }
    if m.writer.is_empty() {
        return "last edited by unattributed (no recorded edit accounts for it)".to_string();
    }
    let label = if m.label.is_empty() { String::new() } else { format!("{}, ", m.label) };
    format!("last edited by {label}writer {}", m.writer)
}

fn error_of(m: &Marker) -> &str {
    if m.error.is_empty() { "an error" } else { &m.error }
}

/// The section of the `builds` readout.
pub fn broken_lines(markers: &[Marker], now_ms: i64) -> Vec<String> {
    if markers.is_empty() {
        return vec!["broken crates: none".to_string()];
    }
    let line = |m: &Marker| format!("  {}  {} min  {}  {}", slashed(&m.crate_dir), minutes_ago(&m.since, now_ms), who(m), m.error).trim_end().to_string();
    std::iter::once("broken crates:".to_string()).chain(markers.iter().map(line)).collect()
}

/// What a writer whose check failed on another's crate sees.
pub fn blocked_text(markers: &[Marker], now_ms: i64) -> String {
    let lines: Vec<String> = markers
        .iter()
        .map(|m| {
            format!(
                "  {} has not compiled since {}Z ({} min): {}\n    {}; it is not your edit: tell {} or your coordinator, and check again once it lands",
                slashed(&m.crate_dir),
                clock(&m.since),
                minutes_ago(&m.since, now_ms),
                error_of(m),
                who(m),
                if m.candidates.is_empty() || m.editors.len() == 1 { "that writer" } else { "those writers" }
            )
        })
        .collect();
    lines.join("\n")
}

/// The one line for a writer of a crate that broke in a file only others edited.
pub fn anothers_text(m: &Marker) -> String {
    format!(
        "{} does not compile: {}. {}, not by you, so it is not yours to fix; only if you changed something that file uses, tell its writer or your coordinator (KIT-T2666).",
        slashed(&m.crate_dir),
        error_of(m),
        who(m)
    )
}

/// What the writer that left the crate broken, or may have, sees.
pub fn culprit_text(markers: &[Marker], now_ms: i64) -> String {
    let shared = markers.iter().all(|m| !m.candidates.is_empty() && m.editors.is_empty());
    let heading = if shared {
        "A crate your edits may have broken does not compile, and every other writer's cargo check and launch check fails on it (KIT-T1245):"
    } else {
        "A crate you edited last does not compile, and every other writer's cargo check and launch check fails on it (KIT-T1245):"
    };
    let mut lines = vec![heading.to_string()];
    lines.extend(markers.iter().flat_map(|m| {
        let checker = m.checker.as_deref().filter(|c| !c.is_empty() && *c != m.writer && !m.names(c));
        let by = checker.map_or_else(String::new, |c| format!("; the check that failed was run by writer {c}, which only reports it"));
        let first = format!(
            "  {}: {} (not compiling since {}Z, {} min{by})",
            slashed(&m.crate_dir),
            error_of(m),
            clock(&m.since),
            minutes_ago(&m.since, now_ms)
        );
        let among = (!m.candidates.is_empty()).then(|| format!("    {}", who(m)));
        std::iter::once(first).chain(m.others.iter().map(|other| format!("    {other}"))).chain(among)
    }));
    lines.push(if shared {
        "Check your own edits of it before any other work and fix what is yours; if they cannot have caused it, tell your coordinator that.".to_string()
    } else {
        "Fix it before any other work. An edit of yours waits by itself for a running build that compiles the file; if the wait ends in a refusal, send the edit again at once.".to_string()
    });
    lines.push(ORDER.to_string());
    lines.join("\n")
}

fn same_crate(a: &str, b: &str) -> bool {
    slashed(a).to_lowercase() == slashed(b).to_lowercase()
}

/// Said of a crate of which it is not known whether it compiles.
const UNCHECKED: &str = "has edits of yours no cargo check has covered";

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
                let state = if u.failed { "FAILED your last cargo check" } else { UNCHECKED };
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
            if *state == UNCHECKED {
                return format!("  YOUR CRATE MAY BE LEFT HALF EDITED: {dir}{this} {state}; if this edit completes one of them, every other writer's check fails until it is in.");
            }
            format!("  YOUR CRATE IS LEFT HALF EDITED: {dir}{this} {state}; every other writer's check of it fails until your change is whole.")
        })
        .collect();
    lines.push(format!("  This refused edit may be the one that completes your change: wait once as below, retry at once, and do nothing else meanwhile. {ORDER}"));
    lines
}
