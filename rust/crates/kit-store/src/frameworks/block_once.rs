//! A Stop hook that blocks on a finding blocks once per distinct finding (hooks/block-once.mjs). One small file per
//! scope in the private state folder, since a record planted in the shared temp folder would swallow a block; any I/O
//! error reads as a first sighting. A gate dry run changes nothing.

use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::private_dir::{private_dir, read_private, write_replacing};
use kit_base::{jstext, Env};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

const FOLDER: &str = "block-once";

fn digest(text: &str) -> String {
    Sha1::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// The private folder and the name of the record of `scope`; None when there is no safe folder.
fn record(scope: &str, env: &Env) -> Option<(String, String)> {
    // A relative home would put the folder under whatever directory the process runs in.
    if !is_local(&env.home_dir(), Style::native()) {
        return None;
    }
    let dir = private_dir(FOLDER, env);
    (!dir.is_empty()).then(|| (dir, format!("claude-kit-block-{}.json", &digest(scope)[..16])))
}

fn join(record: &(String, String)) -> String {
    jspath::join(Style::native(), &[&record.0, &record.1])
}

/// True when `finding` is the last one recorded for `scope`; records nothing.
pub fn already_sighted(scope: &str, finding: &str, env: &Env) -> bool {
    let signature = digest(finding);
    let recorded = record(scope, env).and_then(|r| serde_json::from_str::<Value>(&read_private(&join(&r))).ok());
    recorded.is_some_and(|r| r.get("sig").and_then(Value::as_str) == Some(signature.as_str()))
}

/// True when `finding` differs from the last one recorded for `scope` (and records it).
pub fn first_sighting(scope: &str, finding: &str, env: &Env) -> bool {
    if already_sighted(scope, finding, env) {
        return false;
    }
    let signature = digest(finding);
    if let Some((dir, name)) = record(scope, env).filter(|_| !is_gate_dry_run(env)) {
        // Best effort: a lost record costs a repeated block.
        write_replacing(&dir, &name, &jstext::to_json(&json!({ "sig": signature })));
    }
    true
}

/// Forgets `scope` once its check passes.
pub fn clear_sighting(scope: &str, env: &Env) {
    if let Some(found) = record(scope, env).filter(|_| !is_gate_dry_run(env)) {
        let _ = std::fs::remove_file(join(&found));
    }
}
