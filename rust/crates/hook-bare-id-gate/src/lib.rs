//! Stop (hooks/bare-id-gate.mjs): a warning, never a block, when the closing reply carries ids or a pasted list of them.

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::bare_ids::{bare_id_report, BareIds};
use hook_reply_rules::stop::{closing_text, set, unmarked};
use kit_store::exclusions::{exclude_footer, path_excluded};
use kit_store::unbounded::unbounded_root;

pub const CHECK: &dyn Check = &BareIdGate;

const CHECK_ID: &str = "bare-ids";
const IDS_SHOWN: usize = 8;
const PASTE_SHOWN_UNITS: usize = 160;

pub struct BareIdGate;

fn warning(report: &BareIds) -> String {
    let mut ids: Vec<&str> = Vec::new();
    for id in &report.ids {
        if !ids.contains(&id.as_str()) && ids.len() < IDS_SHOWN {
            ids.push(id);
        }
    }
    let carries = if report.ids.is_empty() { "a pasted list of ids".to_string() } else { ids.join(", ") };
    let mut lines = vec![format!("Ids the maintainer cannot read (KIT-T1462): your closing reply carries {carries}.")];
    if let Some(list) = &report.pasted_list {
        let shown: Vec<u16> = list.encode_utf16().take(PASTE_SHOWN_UNITS).collect();
        lines.push(format!("  pasted list: {}", String::from_utf16_lossy(&shown)));
    }
    lines.extend(
        [
            "His rule: ticket, decision, lever and run ids are left out of replies to him, not even in brackets after the words. Name the thing by",
            "what it does (\"the lane host gets the disk cache\", not its id). A commit hash may appear only in the landing receipt, after the words.",
            "A list of agent or run ids a hook relayed is summarised, never pasted. Ids stay in briefs, commit messages, tickets and the record.",
            "Say it in plain words in the next reply; this is a warning, not a block.",
        ]
        .map(str::to_string),
    );
    lines.join("\n")
}

impl Check for BareIdGate {
    fn name(&self) -> &'static str {
        "bare-id-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        if set(call, "stop_hook_active") || !call.agent().is_empty() {
            return Ok(Answer::pass());
        }
        let root = if call.adopted() { Some(call.root()) } else { unbounded_root(&call.env, &call.cwd) };
        if !root.is_some_and(|root| !path_excluded(&root, CHECK_ID, ".")) {
            return Ok(Answer::pass());
        }
        let report = bare_id_report(&unmarked(&closing_text(call), CHECK_ID, false));
        if !report.flagged() {
            return Ok(Answer::pass());
        }
        Ok(Answer::pass().note(&format!("{}\n{}", warning(&report), exclude_footer(CHECK_ID, &call.transcript()))))
    }
}
