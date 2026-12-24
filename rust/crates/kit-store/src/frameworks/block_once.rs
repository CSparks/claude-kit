//! A Stop hook that blocks on a finding blocks once per distinct finding (hooks/block-once.mjs). One small file per
//! scope in the temp directory; any I/O error reads as a first sighting. A gate dry run changes nothing.

use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

fn digest(text: &str) -> String {
    Sha1::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn file(scope: &str, env: &Env) -> String {
    let name = format!("claude-kit-block-{}.json", &digest(scope)[..16]);
    jspath::join(Style::native(), &[&env.temp_dir(), &name])
}

/// True when `finding` differs from the last one recorded for `scope` (and records it).
pub fn first_sighting(scope: &str, finding: &str, env: &Env) -> bool {
    let signature = digest(finding);
    let path = file(scope, env);
    let recorded = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    if recorded.is_some_and(|r| r.get("sig").and_then(Value::as_str) == Some(signature.as_str())) {
        return false;
    }
    if !is_gate_dry_run(env) {
        // Best effort: a lost record costs a repeated block.
        let _ = std::fs::write(path, jstext::to_json(&json!({ "sig": signature })));
    }
    true
}

/// Forgets `scope` once its check passes.
pub fn clear_sighting(scope: &str, env: &Env) {
    if !is_gate_dry_run(env) {
        let _ = std::fs::remove_file(file(scope, env));
    }
}
