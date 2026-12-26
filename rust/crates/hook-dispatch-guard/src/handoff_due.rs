//! The hours left before the UAT handoff is due, shown when a writer is dispatched close to the limit (KIT-T2350).
//! It refuses nothing.

use kit_store::questions::uat_day::{uat_root, uat_status, UAT_CHECK, UAT_LIMIT_HOURS, UAT_WARN_HOURS};
use tree_changes::turns_of;

use crate::facts::Facts;

/// None for a reader, with the check excluded, or with more than UAT_WARN_HOURS left.
pub(crate) fn handoff_due_line(facts: &Facts) -> Option<String> {
    if facts.read_only() || facts.excluded(UAT_CHECK) {
        return None;
    }
    let call = facts.call;
    let status = uat_status(&turns_of(call), &uat_root(facts.root, &call.env), call.clock.now_ms)?;
    let left = UAT_LIMIT_HOURS - status.hours;
    if left > UAT_WARN_HOURS {
        return None;
    }
    let time = if status.over { "overdue".to_string() } else { format!("{left:.0} h left") };
    Some(format!(
        "UAT handoff: {time} ({:.0} of {UAT_LIMIT_HOURS} h of session work used). Which running piece is the next handoff? Name it to him, keep it narrow, and let its builds go first.",
        status.hours
    ))
}

#[cfg(test)]
mod tests {
    use hook_core::testing::{TempDir, TestCall};
    use kit_store::questions::uat_day::{note_activity, uat_log};
    use serde_json::json;
    use tree_changes::turns_of;

    use crate::advice::on_pass;
    use crate::facts::{Facts, Report};

    const HOUR_MS: i64 = 3_600_000;
    /// 2026-01-01T00:00:00Z, the time of the last handoff.
    const HANDOFF_MS: i64 = 1_767_225_600_000;

    fn shown(hours_worked: i64, prompt: &str) -> String {
        let temp = TempDir::new("handoff-due");
        temp.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        let root = temp.path("repo");
        temp.write("repo/.ai/uat-handoffs.jsonl", "{\"at\":\"2026-01-01T00:00:00.000Z\",\"run\":\"x\",\"do\":\"y\"}\n");
        assert!(std::path::Path::new(&uat_log(&root)).exists());
        let input = json!({ "subagent_type": "general-purpose", "prompt": prompt });
        let call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Agent", "session_id": "S1", "cwd": root, "tool_input": input }))
            .cwd(&root)
            .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
            .env("CLAUDE_PROJECT_DIR", &root)
            // The checkout holder is written under the home folder.
            .env("HOME", &temp.path("home"))
            .env("USERPROFILE", &temp.path("home"))
            .now_ms(HANDOFF_MS + hours_worked * HOUR_MS)
            .build();
        for hour in (1..=hours_worked).step_by(1) {
            note_activity(&turns_of(&call), &root, HANDOFF_MS + hour * HOUR_MS);
        }
        let facts = Facts::new(&call, &root, &input, true, prompt);
        let mut report = Report::default();
        on_pass(&facts, &mut report, &[]);
        format!("{:?}", report.answer(None))
    }

    #[test]
    fn an_asset_brief_that_names_no_real_object_is_told_so_and_not_refused() {
        use crate::advice::brief_notes;
        let told = |kind: &str, prompt: &str| {
            let temp = TempDir::new("asset-brief");
            temp.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
            let root = temp.path("repo");
            let input = json!({ "subagent_type": kind, "prompt": prompt });
            let call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Agent", "session_id": "S1", "cwd": root, "tool_input": input }))
                .cwd(&root)
                .env("HOME", &temp.path("home"))
                .env("USERPROFILE", &temp.path("home"))
                .build();
            let facts = Facts::new(&call, &root, &input, true, prompt);
            brief_notes(&facts, &mut Report::default()).join("\n")
        };
        let asset = "claude-kit:game-asset-artist";
        assert!(told(asset, "make a door").contains("asset-brief"));
        assert!(told("general-purpose", "[job: asset] make a door").contains("asset-brief"));
        assert!(!told(asset, "[real-object: 1950s five-panel fir door] make it").contains("asset-brief"));
        assert!(!told("claude-kit:implementer", "fix the lap counter").contains("asset-brief"));
    }

    #[test]
    fn a_writer_dispatched_near_the_limit_is_shown_the_hours_left_and_nothing_is_refused() {
        let near = shown(21, "build the lap counter");
        assert!(near.contains("3 h left") && near.contains("Which running piece") && near.contains("refusal: None"), "{near}");
        assert!(shown(26, "build the lap counter").contains("overdue"));
        assert!(!shown(10, "build the lap counter").contains("Which running piece"), "far from the limit");
        assert!(!shown(21, "[read-only: a look] read the code").contains("Which running piece"), "a reader");
    }
}
