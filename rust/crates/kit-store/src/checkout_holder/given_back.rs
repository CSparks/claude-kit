//! What the end of an agent took from its claims, kept for a day beside the registry (KIT-T2647). It holds nobody up: only the
//! same agent, resumed, is told that a file it changed before is its own. Another writer's claim on the file ends that.

use std::time::UNIX_EPOCH;

use kit_base::local_files::{entries, metadata};
use serde_json::{Map, Value};

use super::{file_name, join, object, read_entry, remove, text, tree_hash, Entry, Holders, PRUNE_AFTER_MS};

impl Holders {
    fn given_back_dir(&self, tree: &str) -> String {
        join(&[&format!("{}.given-back", self.dir.trim_end_matches(['/', '\\'])), &tree_hash(tree)])
    }

    fn given_back_files(&self, tree: &str) -> Vec<String> {
        let dir = self.given_back_dir(tree);
        // Before the first agent ended there is no folder.
        entries(&dir).map(|entries| entries.map(|entry| join(&[&dir, &entry.file_name().to_string_lossy()])).collect()).unwrap_or_default()
    }

    /// Keeps the claims of an agent's record that is about to be removed, with those it gave back before.
    pub(super) fn keep_given_back(&self, claimed: &Entry) {
        let (tree, agent) = (text(claimed, "tree"), text(claimed, "agent"));
        if tree.is_empty() || agent.is_empty() {
            return;
        }
        for file in self.given_back_files(tree) {
            let written = metadata(&file).and_then(|meta| meta.modified()).ok().and_then(|at| at.elapsed().ok());
            if written.is_some_and(|age| age.as_millis() >= PRUNE_AFTER_MS as u128) {
                // One that cannot be removed is read by nobody.
                let _ = remove(&file);
            }
        }
        let file = join(&[&self.given_back_dir(tree), &file_name(agent)]);
        let mut claims = read_entry(&file).map(|entry| object(&entry, "claims")).unwrap_or_default();
        claims.extend(object(claimed, "claims"));
        let entry = [("agent", agent.into()), ("claims", Value::Object(claims))].map(|(key, value): (&str, Value)| (key.to_string(), value));
        // The release goes on; the agent is then asked to name its files, as an unrecorded writer is.
        let _ = self.write_entry(&file, Map::from_iter(entry));
    }

    /// Drops `rel` from what agents gave back, where `of` says so of the agent.
    pub(super) fn forget_given_back(&self, tree: &str, rel: &str, of: impl Fn(&str) -> bool) {
        for file in self.given_back_files(tree) {
            let Some(mut entry) = read_entry(&file).filter(|entry| of(text(entry, "agent"))) else { continue };
            let mut claims = object(&entry, "claims");
            if claims.shift_remove(rel).is_some() {
                entry.insert("claims".into(), Value::Object(claims));
                let _ = self.write_entry(&file, entry);
            }
        }
    }

    /// The files the agent had claimed when it last ended, each with the HEAD of its last write.
    pub fn given_back(&self, tree: &str, agent: &str, now_ms: i64) -> Map<String, Value> {
        if agent.is_empty() {
            return Map::new();
        }
        let file = join(&[&self.given_back_dir(tree), &file_name(agent)]);
        let written = metadata(&file).and_then(|meta| meta.modified()).ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok());
        let is_kept = written.is_some_and(|at| now_ms - i64::try_from(at.as_millis()).unwrap_or(0) < PRUNE_AFTER_MS);
        read_entry(&file).filter(|entry| is_kept && text(entry, "agent") == agent).map(|entry| object(&entry, "claims")).unwrap_or_default()
    }
}
