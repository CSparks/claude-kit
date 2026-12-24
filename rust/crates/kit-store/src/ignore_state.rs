//! The ignored part of a repo's working tree (hooks/lib/ignore-state.mjs). The snapshot serializes in the JavaScript's
//! key order, since turn state holds it.

use kit_base::Env;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct IgnoreConfig {
    pub excludes: String,
    pub info: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub rules: Map<String, Value>,
    pub config: IgnoreConfig,
    pub entries: Map<String, Value>,
    pub truncated: bool,
}

/// The ignore state now, its listing uncut.
#[derive(Clone, Debug, Default)]
pub struct Capture {
    pub rules: Map<String, Value>,
    pub config: IgnoreConfig,
    pub listed: Vec<String>,
}

pub fn capture_ignore(root: &str, env: &Env) -> Capture {
    todo!()
}

pub fn ignore_snapshot(root: &str, env: &Env) -> Snapshot {
    todo!()
}

/// `isSourcePath` and `isGeneratedPath` of hooks/lib/source-path.mjs, which lives above this crate.
pub struct SourceTests<'a> {
    pub is_source: &'a dyn Fn(&str) -> bool,
    pub is_generated: &'a dyn Fn(&str) -> bool,
}

/// Source files ignored now that the call may have hidden.
pub fn new_ignored_sources(root: &str, before: &Snapshot, current: &Capture, tests: &SourceTests, env: &Env) -> Vec<String> {
    todo!()
}
