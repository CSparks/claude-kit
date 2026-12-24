//! Freshness of the session anchor `.ai/SESSION.md` (hooks/lib/session.mjs).

use kit_base::jspath::{self, Style};
use kit_base::{exec, jstext, stat_cache, time, Env};

use crate::js;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Staleness {
    /// The anchor predates the last commit.
    pub stale: bool,
    pub session_days: i64,
}

/// The anchor's modification time in milliseconds, or 0 when it cannot be read.
pub fn session_mtime_ms(root: &str) -> f64 {
    let anchor = jspath::join(Style::native(), &[root, ".ai", "SESSION.md"]);
    std::fs::metadata(anchor).map_or(0.0, |meta| stat_cache::mtime_ms(&meta))
}

pub fn session_stale(root: &str, now_ms: i64, env: &Env) -> Staleness {
    let anchor = jspath::join(Style::native(), &[root, ".ai", "SESSION.md"]);
    let Ok(meta) = std::fs::metadata(anchor) else {
        return Staleness::default();
    };
    let out = exec::git(&["-C", root, "log", "-1", "--format=%ct"], root, env);
    let last = jstext::trim(&out);
    if last.is_empty() {
        return Staleness::default();
    }
    let mtime = stat_cache::mtime_ms(&meta);
    let days = ((now_ms as f64 - mtime) / time::MS_PER_DAY as f64).floor() as i64;
    Staleness { stale: mtime < js::number(last) * 1000.0, session_days: days.max(0) }
}
