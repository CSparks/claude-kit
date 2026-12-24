//! The write-ahead record of every submit (scripts/broker/submissions.mjs), read side; the daemon writes it.

use kit_base::jspath::{self, Style};
use kit_base::jsjson;
use serde_json::Value;

use super::build_slot_store::read_rec;

pub const LEDGER: &str = "submissions.jsonl";
pub const SUBMITTED_DIR: &str = "submitted";
const LEDGER_TAIL: usize = 2000;

/// The ledger rows, oldest first; a half written row is left out.
pub fn read_submissions(broker_dir: &str) -> Vec<Value> {
    let Ok(bytes) = std::fs::read(jspath::join(Style::native(), &[broker_dir, LEDGER])) else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.split('\n').filter(|l| !l.is_empty()).collect();
    lines[lines.len().saturating_sub(LEDGER_TAIL)..].iter().filter_map(|l| jsjson::parse(l).ok()).collect()
}

/// The kept job object of `id`.
pub fn submitted_job(broker_dir: &str, id: &str) -> Option<Value> {
    read_rec(&jspath::join(Style::native(), &[broker_dir, SUBMITTED_DIR, &format!("{id}.json")])).filter(|job| !job.is_null())
}
