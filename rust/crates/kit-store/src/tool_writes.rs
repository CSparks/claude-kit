//! The accepted-writes ledger (hooks/lib/tool-writes.mjs): what an Edit or Write tool left in a file, by hash.
//! A writer is `session|agent`; `root` is the checkout and `rel` a repo-relative path.

use std::collections::HashMap;
use std::path::Path;

use kit_base::Env;
use serde_json::Value;

use crate::turn_state::TurnStore;

pub fn hash_of(data: &[u8]) -> String {
    unimplemented!()
}

pub fn writer_id(session: &str, agent: &str) -> String {
    unimplemented!()
}

pub fn writer_session(writer: &str) -> &str {
    unimplemented!()
}

pub fn writer_agent(writer: &str) -> &str {
    unimplemented!()
}

pub fn is_main_thread(writer: &str) -> bool {
    unimplemented!()
}

/// One writer: a subagent by agent id alone, the main thread by session.
pub fn same_writer_id(a: &str, b: &str) -> bool {
    unimplemented!()
}

/// Adds a confirmed entry; `foreign` marks a file that no longer held what its tool was told to write.
pub fn record_tool_write(turns: &TurnStore, root: &str, rel: &str, hash: &str, now_ms: i64, writer: &str, foreign: bool) {
    unimplemented!()
}

/// True when the text of `file` still holds what the tool was told to write.
pub fn holds_input(file: &Path, tool_input: &Value) -> bool {
    unimplemented!()
}

/// Hashes of the content an Edit or Write leaves; empty when unknown.
pub fn predicted_hashes(current: Option<&str>, tool_input: &Value) -> Vec<String> {
    unimplemented!()
}

pub fn record_predicted_write(turns: &TurnStore, root: &str, rel: &str, file: &Path, tool_input: &Value, writer: &str, now_ms: i64, env: &Env) {
    unimplemented!()
}

/// Writers whose clean-based predicted write left exactly `current_hash` in `rel`.
pub fn clean_writers(turns: &TurnStore, root: &str, rel: &str, current_hash: &str) -> Vec<String> {
    unimplemented!()
}

/// Destination to source for every rename git has staged.
pub fn staged_renames(root: &str, env: &Env) -> HashMap<String, String> {
    unimplemented!()
}

pub fn moved_write(turns: &TurnStore, root: &str, rel: &str, session: &str, env: &Env) -> bool {
    unimplemented!()
}

/// True when another writer's tool (or, with `own_confirmed`, `by_writer`'s confirmed one) left one of `hashes` in `rel`
/// at or after `since_ms`.
pub fn tool_write_proves(turns: &TurnStore, root: &str, rel: &str, since_ms: i64, hashes: &[String], by_writer: &str, own_confirmed: bool) -> bool {
    unimplemented!()
}

pub fn holds_last_tool_write(turns: &TurnStore, root: &str, rel: &str) -> bool {
    unimplemented!()
}

pub fn last_save_was_tool_write(turns: &TurnStore, root: &str, rel: &str) -> bool {
    unimplemented!()
}

/// The hashes of the file as is, with LF and with CRLF endings; empty when missing or too large.
pub fn content_hash_variants(root: &str, rel: &str) -> Vec<String> {
    unimplemented!()
}
