//! Stop, a rider of flush (hooks/idle-stop-gate.mjs): under a loop ruling a session with no agent, build or broker job
//! running and no wakeup scheduled is held once.

use hook_core::{Answer, Call, Check, Verdict};
use hook_open_fault_dispatch::has_live_work;
use hook_reply_rules::open_work::{open_loops, told_to_stop};
use hook_reply_rules::quiet_advice::ask_or_quiet;
use hook_reply_rules::stop::{field, reached, set, turn};
use kit_store::exclusions::exclude_footer;

pub const CHECK: &dyn Check = &IdleStopGate;

const CHECK_ID: &str = "idle-stop";
const WAKEUP_TOOLS: [&str; 2] = ["ScheduleWakeup", "CronCreate"];
const DAY_LINE: &str = "Stop only for a question only he can answer (a questionnaire while the rest runs) or a block only he can clear, said plainly.";

pub struct IdleStopGate;

impl Check for IdleStopGate {
    fn name(&self) -> &'static str {
        "idle-stop-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let skipped = set(call, "stop_hook_active") || !call.agent().is_empty() || field(call, "transcript_path").is_empty();
        if skipped || !call.adopted() || call.excluded(CHECK_ID, ".") {
            return Ok(Answer::pass());
        }
        let root = call.root();
        let loops = open_loops(&root);
        if loops.is_empty() || turn(call).is_some_and(|turn| told_to_stop(&turn.last_user)) || has_live_work(call) || reached(call, &WAKEUP_TOOLS) {
            return Ok(Answer::pass());
        }
        let mut lines = vec![
            String::new(),
            format!(
                "Idle with signed work open (KIT-T1889, RDG-D276, RDG-D277): loop ruling {} is in force, no agent, build or broker job is running and this turn scheduled no wakeup.",
                loops.join(", ")
            ),
            "Dispatch the next loop step now (the next fix, critique round or launch check; q gates agent for the tags), or schedule a wakeup.".to_string(),
        ];
        lines.extend(ask_or_quiet(&root, vec![DAY_LINE.to_string()], &call.env, call.clock));
        lines.extend([String::new(), exclude_footer(CHECK_ID, &call.transcript())]);
        Ok(Answer::refuse(lines.join("\n")))
    }
}
