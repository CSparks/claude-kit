//! A refused gated call saved as a dry-run draft (hooks/lib/refused-draft.mjs).

use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_base::private_dir::{private_dir, write_exclusive};
use kit_base::Env;
use serde_json::Value;

use crate::js::re;

pub const DRAFT_FOLDER: &str = "refused-drafts";
const NAME_RANDOM_BYTES: usize = 6;

/// The file written, with `/` separators; empty when skipped, when no safe folder exists, or on any error. An empty
/// `id` is the time `now_ms`.
pub fn save_refused_draft(gate: &str, draft: &Value, id: &str, now_ms: i64, env: &Env) -> String {
    if is_gate_dry_run(env) {
        return String::new();
    }
    let dir = private_dir(DRAFT_FOLDER, env);
    let mut random = [0u8; NAME_RANDOM_BYTES];
    if dir.is_empty() || getrandom::getrandom(&mut random).is_err() {
        return String::new();
    }
    let id = Some(id).filter(|i| !i.is_empty()).map_or_else(|| now_ms.to_string(), str::to_string);
    let safe = re!(r"[^\w-]").replace_all(&id, "");
    let hex: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let file = jspath::join(Style::native(), &[&dir, &format!("{gate}-{safe}-{hex}.json")]);
    let Ok(body) = serde_json::to_string_pretty(draft) else { return String::new() };
    if write_exclusive(&file, &format!("{body}\n")) {
        file.replace('\\', "/")
    } else {
        String::new()
    }
}

/// The refusal's closing line.
pub fn draft_line(gate: &str, file: &str) -> String {
    if file.is_empty() {
        format!("Before you resend: write the call to a file and run q gates {gate} --draft <file.json> until it prints PASS.")
    } else {
        format!("Before you resend: this call is saved as {file}. Edit that file with the fixes, run q gates {gate} --draft {file} until it prints PASS, then send what it holds.")
    }
}
