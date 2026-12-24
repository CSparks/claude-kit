//! Which other writers are live in a checkout, for the delete rule of the source-shell gate
//! (hooks/lib/live-writers.mjs). A lift rests on "no live writer", so these read the registry strictly.

use std::io::{Error, ErrorKind};

use kit_base::exec::git_try;
use kit_base::Env;
use kit_store::agent_claims::describe_writer;
use kit_store::checkout_holder::{Entry, Holders};
use kit_store::dispatch::live_claims::overlapping_holders;
use kit_store::session_overlap::{committed_since, AuthoredByOther, OverlapQuery};
use kit_store::tickets::tool_write_ledger::tool_write_entries;
use kit_store::tool_writes::{content_hash_variants, same_writer_id, writer_agent, writer_id, writer_session};
use kit_store::turn_state::TurnStore;
use serde_json::Value;

use super::delete_judge::LiveWriters;
use super::shell_snapshot::content_hash_of;

pub struct Registry<'a> {
    pub holders: &'a Holders,
    pub turns: &'a TurnStore,
    pub env: &'a Env,
    pub now_ms: i64,
    pub authored_by_other: AuthoredByOther<'a>,
}

fn text<'a>(entry: &'a Entry, key: &str) -> &'a str {
    entry.get(key).and_then(Value::as_str).unwrap_or("")
}

fn describe_session(holder: &Entry) -> String {
    let label = text(holder, "label");
    let label = if label.is_empty() { "writer" } else { label };
    format!("the {label} of session {}", text(holder, "session"))
}

fn same_writer(claimant: &Entry, session: &str, agent: &str) -> bool {
    text(claimant, "session") == session && text(claimant, "agent") == agent
}

fn unique(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

impl Registry<'_> {
    /// Writers whose tool left the bytes `rel` holds now and that are live.
    fn ledger_writers(&self, root: &str, rel: &str, caller: &str, claimants: &[Entry], holders: &[Entry]) -> Vec<String> {
        // A record of the same text under either line ending is that writer's (KIT-D217).
        let hashes = content_hash_variants(root, rel);
        let entries = tool_write_entries(self.turns, root, rel);
        let writers = unique(
            entries
                .iter()
                .filter(|e| e.get("h").and_then(Value::as_str).is_some_and(|held| hashes.iter().any(|h| h == held)))
                .filter_map(|e| e.get("w").and_then(Value::as_str))
                .filter(|w| !w.is_empty() && !same_writer_id(w, caller))
                .map(str::to_string),
        );
        writers
            .iter()
            .filter_map(|w| {
                let (session, agent) = (writer_session(w), writer_agent(w));
                let live = claimants.iter().any(|c| same_writer(c, session, agent))
                    || holders.iter().any(|h| text(h, "session") == session && (agent.is_empty() || text(h, "agent") == agent));
                live.then(|| {
                    let mut writer = Entry::new();
                    writer.insert("session".into(), session.into());
                    writer.insert("agent".into(), agent.into());
                    describe_writer(&writer)
                })
            })
            .collect()
    }
}

impl LiveWriters for Registry<'_> {
    fn file_holders(&self, root: &str, rel: &str, caller: &str) -> std::io::Result<Vec<String>> {
        if !git_try(&["rev-parse", "--git-dir"], root, self.env).ok {
            return Err(Error::new(ErrorKind::Other, format!("git cannot read {root}")));
        }
        let (session, agent) = (writer_session(caller), writer_agent(caller));
        let claimants = self.holders.live_claimants(root, self.now_ms, true)?;
        let holders = self.holders.live_holders(root, self.now_ms, true)?;
        let claiming = claimants.iter().filter(|c| {
            !same_writer(c, session, agent)
                && c.get("claims").and_then(Value::as_object).and_then(|claims| claims.get(rel)).is_some_and(|head| {
                    !committed_since(root, rel, head.as_str().unwrap_or(""), self.env)
                })
        });
        let paths = [rel.to_string()];
        let query = OverlapQuery {
            holders: self.holders,
            turns: self.turns,
            tree: root,
            session,
            paths: &paths,
            now_ms: self.now_ms,
            env: self.env,
            authored_by_other: self.authored_by_other,
        };
        let sessions = overlapping_holders(&query, "", &content_hash_of)?;
        let named = claiming
            .map(describe_writer)
            .chain(sessions.iter().map(|overlap| describe_session(&overlap.holder)))
            .chain(self.ledger_writers(root, rel, caller, &claimants, &holders));
        Ok(unique(named))
    }

    fn writers_for(&self, root: &str, rel: &str, caller: &str) -> std::io::Result<Vec<String>> {
        let holders = self.file_holders(root, rel, caller)?;
        if holders.is_empty() { self.other_writers(root, caller) } else { Ok(holders) }
    }

    fn other_writers(&self, root: &str, caller: &str) -> std::io::Result<Vec<String>> {
        let claimants = self.holders.live_claimants(root, self.now_ms, true)?;
        let holders = self.holders.live_holders(root, self.now_ms, true)?;
        let claimants = claimants
            .iter()
            .filter(|e| !same_writer_id(&writer_id(text(e, "session"), text(e, "agent")), caller))
            .map(describe_writer);
        let sessions =
            holders.iter().filter(|h| text(h, "session") != writer_session(caller)).map(describe_session);
        Ok(unique(claimants.chain(sessions)))
    }
}

/// The names for a block text: none when the registry cannot be read.
pub fn live_writer_names(registry: &Registry, root: &str, rel: &str, caller: &str) -> Vec<String> {
    registry.writers_for(root, rel, caller).unwrap_or_default()
}
