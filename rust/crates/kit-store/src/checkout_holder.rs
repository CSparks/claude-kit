//! Which session holds a checkout with a live writer, and which files each writer has claimed
//! (hooks/lib/checkout-holder.mjs). Entries keep every key of their JSON file.

use std::path::PathBuf;

use kit_base::Env;
use serde_json::{Map, Value};

pub const HOLDER_WINDOW_MS: i64 = 15 * 60 * 1000;

pub type Entry = Map<String, Value>;

/// `CLAUDE_KIT_HOLDERS_DIR`, else `<home>/.claude/claude-kit-holders`.
pub fn holders_dir(env: &Env) -> PathBuf {
    unimplemented!()
}

/// One beat of a session's hold on a checkout; an empty text field keeps the previous value.
#[derive(Clone, Copy, Debug, Default)]
pub struct Beat<'a> {
    pub tree: &'a str,
    pub session: &'a str,
    pub label: &'a str,
    pub agent: &'a str,
    pub origin: &'a str,
    /// A path whose earlier refusal this edit clears.
    pub edited: &'a str,
    pub now_ms: i64,
}

/// One writer's claim on a file it changed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Claim<'a> {
    pub tree: &'a str,
    pub session: &'a str,
    pub agent: &'a str,
    pub label: &'a str,
    pub rel: &'a str,
    pub head: &'a str,
    pub now_ms: i64,
}

#[derive(Clone, Debug)]
pub struct AgentEntry {
    pub agent: String,
    pub beat_at: i64,
    /// "hold" or "claim".
    pub kind: &'static str,
}

#[derive(Clone, Debug)]
pub struct Holders {
    pub dir: PathBuf,
}

impl Holders {
    pub fn beat(&self, beat: &Beat) {
        unimplemented!()
    }

    pub fn refuse_edit(&self, tree: &str, session: &str, path: &str, now_ms: i64) {
        unimplemented!()
    }

    /// `(file, first_seen_ms)` for claims with no recorded write HEAD.
    pub fn note_legacy_claims(&self, tree: &str, session: &str, files: &[String], now_ms: i64) -> Vec<(String, i64)> {
        unimplemented!()
    }

    /// Holds inside the window, each with `file` added. With `strict`, an unreadable registry is an error.
    pub fn live_holders(&self, tree: &str, now_ms: i64, strict: bool) -> std::io::Result<Vec<Entry>> {
        unimplemented!()
    }

    pub fn release_tree(&self, tree: &str, session: &str) {
        unimplemented!()
    }

    pub fn release_agent(&self, agent: &str) {
        unimplemented!()
    }

    pub fn agent_entries(&self, id: &str) -> Vec<AgentEntry> {
        unimplemented!()
    }

    pub fn claim_file(&self, claim: &Claim) {
        unimplemented!()
    }

    /// Writers of every session in `tree` with a claim still standing.
    pub fn live_claimants(&self, tree: &str, now_ms: i64, strict: bool) -> std::io::Result<Vec<Entry>> {
        unimplemented!()
    }
}
