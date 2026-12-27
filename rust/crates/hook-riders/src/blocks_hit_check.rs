//! SubagentStop: holds a subagent once whose run hit a kit hook block and whose report carries no `Blocks hit:` line
//! (hooks/blocks-hit-check.mjs). A report that calls a block "gate too strict" records that verdict for its check.

use hook_core::strictness::record_reported_verdict;
use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::stop::{field, set};
use hook_session_rules::blocks_hit::{agent_report, agent_reports, kit_blocks, names_blocks, strict_checks, waiting_turn, BLOCKS_HIT_RULE};
use kit_base::jspath::Style;
use kit_base::jstext;
use kit_base::local_path::is_local;
use kit_store::exclusions::exclude_footer;

use crate::asset_handback;

const CHECK_ID: &str = "blocks-hit";

pub struct BlocksHitCheck;

impl Check for BlocksHitCheck {
    fn name(&self) -> &'static str {
        "blocks-hit-check"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let file = [field(call, "agent_transcript_path"), field(call, "agentTranscriptPath")].into_iter().find(|f| !f.is_empty()).unwrap_or("");
        let excluded = !call.root().is_empty() && call.excluded(CHECK_ID, ".");
        if set(call, "stop_hook_active") || !is_local(file, Style::native()) || excluded {
            return Ok(Answer::pass());
        }
        asset_handback::note(call, file);
        let blocks = kit_blocks(file, &call.env);
        if blocks.is_empty() {
            return Ok(Answer::pass());
        }
        let report = agent_reports(file).into_iter().find(|report| names_blocks(report)).unwrap_or_else(|| agent_report(file));
        if names_blocks(&report) {
            let line = report.split('\n').find(|line| line.to_lowercase().contains("too strict")).unwrap_or("");
            let checks: Vec<String> = blocks.iter().map(|block| block.check.clone()).collect();
            for check in strict_checks(&report, &checks) {
                let note = format!("agent report: {}", jstext::trim(line));
                record_reported_verdict(&call.env, field(call, "session_id"), &check, &note, call.clock.now_ms);
            }
            return Ok(Answer::pass());
        }
        if waiting_turn(file, &call.env) {
            return Ok(Answer::pass());
        }
        let mut lines = vec![String::new(), format!("Your run hit {} kit hook block(s) and your report has no `Blocks hit:` line (KIT-T1884):", blocks.len())];
        lines.extend(blocks.iter().map(|block| format!("  - {}: {}", block.check, block.line)));
        lines.extend([BLOCKS_HIT_RULE.to_string(), "Deliver your full report again with that line added.".to_string(), String::new()]);
        lines.push(exclude_footer(CHECK_ID, &call.transcript()));
        Ok(Answer::refuse(lines.join("\n")))
    }
}
