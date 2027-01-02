//! Storage of the accepted-writes ledger (hooks/lib/tool-write-ledger.mjs): one appended record per entry, after any
//! state file an older version wrote.

use std::collections::{HashMap, HashSet};

use kit_base::jstext;
use serde_json::Value;

use crate::turn_state::TurnStore;

pub(super) const SLOT: &str = "toolwrites";
pub const TOOL_WRITE_ENTRIES_MAX: usize = 300;

pub fn append_tool_write_entries(turns: &TurnStore, root: &str, entries: &[Value]) {
    for entry in entries {
        turns.append_record(root, SLOT, entry);
    }
}

/// Every entry, of the appended ones those whose line holds `needle`.
fn all_entries(turns: &TurnStore, root: &str, needle: &str) -> Vec<Value> {
    let legacy = turns.read(root, SLOT);
    let mut all = legacy.as_ref().and_then(|state| state.get("entries")).and_then(Value::as_array).cloned().unwrap_or_default();
    all.extend(turns.read_records_containing(root, SLOT, needle));
    all.retain(Value::is_object);
    all
}

/// The newest `TOOL_WRITE_ENTRIES_MAX` entries of `rel`, oldest first.
pub fn tool_write_entries(turns: &TurnStore, root: &str, rel: &str) -> Vec<Value> {
    let mut own = all_entries(turns, root, &jstext::to_json(&Value::from(rel)));
    own.retain(|entry| entry.get("p").and_then(Value::as_str) == Some(rel));
    own.split_off(own.len().saturating_sub(TOOL_WRITE_ENTRIES_MAX))
}

/// The whole ledger of a root, read once, for a judgement that asks about many paths: it runs to megabytes, and
/// [`tool_write_entries`] reads all of it for each path.
pub struct ToolWrites(HashMap<String, Vec<Value>>);

impl ToolWrites {
    pub fn read(turns: &TurnStore, root: &str) -> ToolWrites {
        let mut by_path: HashMap<String, Vec<Value>> = HashMap::new();
        for entry in all_entries(turns, root, "") {
            if let Some(path) = entry.get("p").and_then(Value::as_str).map(str::to_string) {
                by_path.entry(path).or_default().push(entry);
            }
        }
        ToolWrites(by_path)
    }

    /// What [`tool_write_entries`] gives of `rel`.
    pub fn entries(&self, rel: &str) -> &[Value] {
        let own = self.0.get(rel).map_or(&[][..], Vec::as_slice);
        &own[own.len().saturating_sub(TOOL_WRITE_ENTRIES_MAX)..]
    }
}

/// Every hash recorded per path, uncapped, from one read.
pub fn tool_write_hashes(turns: &TurnStore, root: &str) -> HashMap<String, HashSet<String>> {
    let mut by_path: HashMap<String, HashSet<String>> = HashMap::new();
    for entry in all_entries(turns, root, "") {
        let text = |key: &str| entry.get(key).and_then(Value::as_str).map(str::to_string);
        if let (Some(path), Some(hash)) = (text("p"), text("h")) {
            by_path.entry(path).or_default().insert(hash);
        }
    }
    by_path
}
