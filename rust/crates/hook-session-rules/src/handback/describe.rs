//! The notice line of one open-work item (the `describe` of hooks/lib/handback.mjs).

use kit_base::jspath::{self, Style};
use kit_store::dispatch::Row;
use kit_store::questions::agent_format::agent_ref;

use super::{Item, Options};
use crate::reopened::SILENT_MS;
use crate::successor::field;

const SHA_SHOWN: usize = 8;
const MS_PER_MIN: i64 = 60 * 1000;

fn short(sha: &str) -> String {
    sha.chars().take(SHA_SHOWN).collect()
}

pub(super) fn describe(item: &Item, row: &Row, options: &Options) -> String {
    let ticket = item.ticket.as_deref();
    let job = item.job.as_deref().unwrap_or("");
    let ctx = ticket.map_or(String::new(), |t| format!(" for {t}"));
    let agent = agent_ref(row, options.ladder);
    let id = field(row, "id");
    let script = |name: &str| jspath::join(Style::native(), &[options.host.kit_root, "scripts", "broker", name]);
    let ack = script("ack.mjs");
    let named = ticket.unwrap_or("null");
    match (item.kind, item.step) {
        ("result-ready", step) => {
            let commit = short(item.landed.as_deref().unwrap_or(""));
            let landed = if item.landed.is_some() { format!(" (landed {commit})") } else { String::new() };
            let purged = if item.purged { " [result file purged; finished.log holds the verdict]" } else { "" };
            let lead = format!("RESULT READY: {job} {}{landed}{ctx}{purged}; agent {agent} finished it", item.verdict.as_deref().unwrap_or(""));
            let signed = "If the maintainer signs it:";
            match step {
                "ack" => format!(
                    "{lead} and is not resumable here. {signed} verify {commit} is on main and recorded in {}, then node \"{ack}\" {job}",
                    ticket.unwrap_or("the ticket")
                ),
                "fresh-worker" => format!("{lead} and is not resumable here. {signed} a fresh worker citing {}, briefed from its Handoff", ticket.unwrap_or("the job")),
                _ => format!("{lead}. {signed} SendMessage {id} to finish from its Handoff (acks the job)"),
            }
        }
        ("job-lost", "resubmit") => format!(
            "JOB LOST: {job}{ctx} left the queue with no result (agent {agent} ended); a kept copy exists. If the maintainer signs it: node \"{}\" {job}",
            script("resubmit.mjs")
        ),
        ("job-lost", "fresh-worker") => format!(
            "JOB LOST: {job}{ctx}, no kept copy (agent {agent} ended). If the maintainer signs it: a fresh worker citing {named}, briefed from the ticket Notes and git log --grep={named}"
        ),
        ("job-lost", _) => format!("JOB LOST, UNRECOVERABLE: {job} (agent {agent}) has no result, no kept copy and no ticket to rebuild from"),
        ("reopened", _) => format!("REOPENED, SILENT: {named} ({agent}) was resumed by SendMessage and has written nothing for {} min", SILENT_MS / MS_PER_MIN),
        ("successor", _) => format!(
            "RETIRED WITH HANDOFF: {named} ({agent}) has open work and no dispatch has cited it. The ticket may be superseded or stale: the maintainer decides. If its Handoff shows nothing is owed: node \"{ack}\" --handoff {id} --reason \"<why>\""
        ),
        _ => format!(
            "AGENT {}: {agent} left {named} open with no Handoff. The ticket may be superseded or stale: the maintainer decides. If its files stay locked against a successor or a restore: claims --release {id} --reason \"<why>\"",
            field(row, "status").to_uppercase()
        ),
    }
}
