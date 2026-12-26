//! An asset maker's report without the method's lines is noted for the main thread, never held (KIT-D227).

use std::path::Path;

use hook_core::testing::{TempDir, TestCall};
use hook_core::Check;
use hook_riders::CHECKS;
use serde_json::json;

const FULL: &str = "done\n- **Real object:** Colt Python; photos: a.jpg\nOutline match: 94.2 %, 1.15 mm\nSurfaces per object: frame=1; grip=1\nBlock-only parts: 0\nEdge radius: 0.4 mm\nFinishes: steel: blued\nCompared: sun.png, shade.png, a.jpg, best.png";

/// The notice left after a stop of `agent_type` with `report`, "" when none.
fn noted(agent_type: &str, report: &str) -> String {
    let temp = TempDir::new("asset-handback");
    let row = json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": report }] } });
    let transcript = temp.write("t.jsonl", &format!("{row}\n"));
    let check: &dyn Check = *CHECKS.iter().find(|check| check.name() == "blocks-hit-check").expect("the check");
    let call = TestCall::new(json!({
        "hook_event_name": "SubagentStop", "session_id": "S1", "agent_id": "a1", "agent_type": agent_type,
        "agent_transcript_path": transcript,
    }))
    .cwd(&temp.path(""))
    .env("CLAUDE_KIT_BUILD_SLOT_DIR", &temp.path("slots"));
    assert!(!call.run(check).expect("never a fault").is_refusal(), "it holds nothing");
    let file = temp.path("slots/long-hold-notices/S1--asset-a1.notice");
    if Path::new(&file).exists() { std::fs::read_to_string(file).expect("the notice") } else { String::new() }
}

#[test]
fn an_unfinished_report_is_left_alone_and_a_surface_job_owes_only_its_surface_lines() {
    let asset = "claude-kit:game-asset-artist";
    assert_eq!(noted(asset, "The door is not finished. Handoff: the frame is left."), "");
    assert_eq!(noted(asset, "Surface shaders only.\nFinishes: brick: fired clay\nCompared: sun.png, shade.png, a.jpg, best.png"), "");
    for waiting in ["Both runs are queued and nothing is committed yet. Resume me when the test run ends.", "Resume me when it lands."] {
        assert_eq!(noted(asset, waiting), "", "{waiting}");
    }
    let bare = noted(asset, "This job shapes no model. The shader is in.");
    assert!(bare.contains("no `Finishes:` line") && bare.contains("no `Compared:` line"), "{bare}");
    assert!(!bare.contains("Outline match") && !bare.contains("Real object"), "{bare}");
}

#[test]
fn a_report_without_the_method_s_lines_is_noted_for_the_main_thread() {
    let asset = "claude-kit:game-asset-artist";
    assert_eq!(noted(asset, FULL), "");
    assert_eq!(noted("claude-kit:implementer", "done"), "", "only the asset maker");
    let bare = noted(asset, "The door is built and looks good.");
    for part in ["Real object", "Outline match", "Surfaces per object", "Block-only parts", "Edge radius", "Finishes", "Compared"] {
        assert!(bare.contains(&format!("no `{part}:` line")), "{part}: {bare}");
    }
    let blocks = noted(asset, &FULL.replace("Block-only parts: 0", "Block-only parts: 4").replace("frame=1", "frame=6"));
    assert!(blocks.contains("block-only parts is 4") && blocks.contains("each must be 1"), "{blocks}");
}
