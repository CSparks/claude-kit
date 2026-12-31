//! The ported hooks. An event is answered here once every hook and rider wired to it is on this list.
//! `tests/whole_events.rs` proves the budget of each on the ordinary event of its kind.

use hook_core::Check;

const PORTED: &[&dyn Check] = &[
    hook_agent_roster::CHECK,
    hook_asked_gate::CHECK,
    hook_bare_id_gate::CHECK,
    hook_big_ask_nudge::CHECK,
    hook_branch_guard::CHECK,
    hook_broken_crate_notice::CHECK,
    hook_broker_agent_tag::CHECK,
    hook_broker_log_gate::CHECK,
    hook_broker_wait_gate::RELEASE,
    hook_broker_wait_gate::CHECK,
    hook_build_wrap::CHECK,
    hook_capture_prompt::CHECK,
    hook_claims_release_gate::CHECK,
    hook_clean_room_gate::CHECK,
    hook_closing_reply_gate::CHECK,
    hook_commit_gate::CHECK,
    hook_commit_gate::EMBED_LIST,
    hook_commit_stamp::CHECK,
    hook_context7_ledger::CHECK,
    hook_crate_check::CHECK,
    hook_crate_check::HANDBACK,
    hook_destructive_gate::CHECK,
    hook_dispatch_guard::CHECK,
    hook_dispatch_label::CHECK,
    hook_flush::CHECK,
    hook_framework_drift_stop::CHECK,
    hook_framework_pin::CHECK,
    hook_gate_digest::CHECK,
    hook_hand_write_detect::CHECK,
    hook_handback_directive::CHECK,
    hook_holder_beat::CHECK,
    hook_housekeeping::CHECK,
    hook_idle_stop_gate::CHECK,
    hook_ingest_data::CHECK,
    hook_kit_bug_dispatch_gate::CHECK,
    hook_land_alert::CHECK,
    hook_landed_notice::CHECK,
    hook_legacy_freeze_gate::CHECK,
    hook_license_guard::CHECK,
    hook_live_wiring::CHECK,
    hook_open_fault_dispatch::CHECK,
    hook_orient::CHECK,
    hook_orphan_reaper::CHECK,
    hook_plan_exit_gate::CHECK,
    hook_plan_notice::CHECK,
    hook_pre_write::CHECK,
    hook_process_failure_dispatch::CHECK,
    hook_progress::CHECK,
    hook_prose_ask_gate::CHECK,
    hook_python_stdin_gate::CHECK,
    hook_query_gate::CHECK,
    hook_question_brief_audit::CHECK,
    hook_question_gates::CHECK,
    hook_receipt_note::CHECK,
    hook_red_test_dispatch::CHECK,
    hook_registry_guard::CHECK,
    hook_request_gate::CHECK,
    hook_resume_check::CHECK,
    hook_resume_check::KEPT,
    hook_review_lapse::CHECK,
    hook_row_tag::CHECK,
    hook_rules_start::CHECK,
    hook_search_telemetry::CHECK,
    hook_shell_writes::CHECK,
    hook_shell_writes::HOLD,
    hook_subagent_gate_guide::CHECK,
    hook_successor_gate::CHECK,
    hook_sync_data::CHECK,
    hook_test_exe_in_place_gate::CHECK,
    hook_tool_write_record::CHECK,
    hook_tree_liveness::CHECK,
    hook_upstream_gate::CHECK,
    hook_wait_poll::CHECK,
    hook_workflow_gate::CHECK,
    hook_workspace_crate_guard::CHECK,
    hook_worktree_guard::CHECK,
];

pub fn ported() -> Vec<&'static dyn Check> {
    PORTED.iter().chain(hook_riders::CHECKS).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::riders::RIDERS;
    use hook_core::wiring;

    #[test]
    fn every_port_is_of_a_wired_hook_or_a_rider_and_is_listed_once() {
        let names: Vec<&str> = ported().iter().map(|check| check.name()).collect();
        for name in &names {
            assert!(wiring::runs_somewhere(name) || RIDERS.iter().any(|r| r.hook == *name), "{name} runs on no event");
            assert_eq!(names.iter().filter(|other| *other == name).count(), 1, "{name} is listed twice");
        }
    }
}
