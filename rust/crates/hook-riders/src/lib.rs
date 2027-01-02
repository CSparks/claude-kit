//! The small riders (`hook_core::riders`): notices that a prompt carries to the main thread, the record of the maintainer's
//! questions, and the report line a subagent owes. One module per check.

use hook_core::{Call, Check};
use hook_dispatch_rules::model_lineup::capability_status;
use hook_reply_rules::stop::turn_store;
use kit_base::Env;
use serde_json::Value;

mod accidental_stop;
mod agent_size_notice;
mod asked_capture;
mod asset_handback;
mod blocks_hit_check;
mod capability_stale_notice;
mod check_fault_notice;
mod design_rulings_notice;
mod framework_map_notice;
mod gates_off_notice;
mod habit_reminder_notice;
mod quiet_agent;
mod reply_shape_notice;
mod rules_notice;
mod session_words;
mod uat_due_notice;
mod web_ui;

pub const CHECKS: &[&dyn Check] = &[
    &asked_capture::AskedCapture,
    &uat_due_notice::UatDueNotice,
    &capability_stale_notice::CapabilityStaleNotice,
    &reply_shape_notice::ReplyShapeNotice,
    &habit_reminder_notice::HabitReminderNotice,
    &check_fault_notice::CheckFaultNotice,
    &blocks_hit_check::BlocksHitCheck,
    &gates_off_notice::GatesOffNotice,
    &design_rulings_notice::DesignRulingsNotice,
    &framework_map_notice::FrameworkMapNotice,
    &rules_notice::RulesNotice,
    &quiet_agent::QuietAgentNotice,
    &accidental_stop::AccidentalStop,
    &agent_size_notice::AgentSizeNotice,
];

/// Reads the capability table as the stale-table notice does, into this process's caches: a published copy asks git for
/// the committed table once a commit, and a prompt need not wait for that. Writes nothing.
pub fn read_ahead(env: &Env, kit_root: &str, now_ms: i64) {
    // A table that cannot be read is the check's to report.
    let _ = capability_status(env, kit_root, now_ms);
}

/// The repo's kept state differs from `told`, which is then kept: a notice is given once per state.
fn news(call: &Call, root: &str, slot: &str, told: &Value) -> bool {
    let turns = turn_store(call);
    if turns.read(root, slot).as_ref() == Some(told) {
        return false;
    }
    turns.write(root, told, slot);
    true
}
