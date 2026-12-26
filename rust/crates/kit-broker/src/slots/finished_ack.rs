//! Which finished jobs the orchestrator has picked up (scripts/broker/finished-ack.mjs):
//! `<target>/broker/finished.ack`, one `<ISO time> <job id> <by>` line per acknowledgement.

use std::collections::HashSet;
use std::io::{self, Write};

use kit_base::jspath::{self, Style};

use super::iso_time::iso_string;
use crate::finished_log::read_finished;

pub const ACK_LOG: &str = "finished.ack";
const AGENT_PREFIX: usize = 8;

fn ack_file(broker_dir: &str) -> String {
    jspath::join(Style::native(), &[broker_dir, ACK_LOG])
}

/// The acknowledged job ids.
pub fn read_acks(broker_dir: &str) -> HashSet<String> {
    let Ok(bytes) = std::fs::read(ack_file(broker_dir)) else { return HashSet::new() };
    let text = String::from_utf8_lossy(&bytes);
    text.split('\n').filter(|l| !l.is_empty()).filter_map(|l| l.split(' ').nth(1)).map(str::to_string).collect()
}

/// Whether two agent ids share their first eight characters.
pub fn same_agent(a: &str, b: &str) -> bool {
    agent_key(a).is_some_and(|key| agent_key(b) == Some(key))
}

/// What `same_agent` compares, for a caller that groups records by agent: none for an empty id.
pub fn agent_key(id: &str) -> Option<Vec<u16>> {
    (!id.is_empty()).then(|| id.encode_utf16().take(AGENT_PREFIX).collect())
}

/// Appends one line per job not yet acknowledged; the ids added.
pub fn ack_jobs(broker_dir: &str, jobs: &[&str], by: &str, now_ms: i64) -> io::Result<Vec<String>> {
    let have = read_acks(broker_dir);
    let mut added: Vec<String> = Vec::new();
    for &job in jobs {
        if !job.is_empty() && !have.contains(job) && !added.iter().any(|a| a == job) {
            added.push(job.to_string());
        }
    }
    if added.is_empty() {
        return Ok(added);
    }
    std::fs::create_dir_all(broker_dir)?;
    let now = iso_string(now_ms);
    let by = if by.is_empty() { "orchestrator" } else { by };
    let lines: String = added.iter().map(|job| format!("{now} {job} {by}\n")).collect();
    std::fs::OpenOptions::new().create(true).append(true).open(ack_file(broker_dir))?.write_all(lines.as_bytes())?;
    Ok(added)
}

/// Acknowledges every finished job the agent submitted: reopening it picks them up.
pub fn ack_agent(broker_dir: &str, agent_id: &str, by: &str, now_ms: i64) -> io::Result<Vec<String>> {
    let finished = read_finished(broker_dir);
    let jobs: Vec<&str> =
        finished.iter().filter(|f| same_agent(f.agent.as_deref().unwrap_or(""), agent_id)).map(|f| f.job.as_str()).collect();
    let reopened = format!("reopened:{agent_id}");
    ack_jobs(broker_dir, &jobs, if by.is_empty() { &reopened } else { by }, now_ms)
}
