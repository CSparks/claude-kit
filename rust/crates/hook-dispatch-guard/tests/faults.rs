//! Data the gate cannot read lets the launch through, and the agent is told.

#[allow(dead_code)]
mod world;

use hook_parity::Side;
use serde_json::{json, Value};
use world::{at, pair, run, Run};

const BRIEF: &str = "[job: ui-creative] [prior-work-checked: none] fix KIT-T9002 per KIT-D009, the lap counter.";

fn launch(sides: &[Side; 2]) -> Run {
    let input = json!({ "subagent_type": "general-purpose", "description": "[Opus 5.0] do it", "model": "opus", "prompt": BRIEF });
    let ran = run(sides, &|_| input.clone(), &|_| json!({}));
    println!("javascript: {} {}{}", ran.javascript.status, ran.javascript.stdout, ran.javascript.stderr);
    println!("rust: {} {}{}", ran.rust.status, ran.rust.stdout, ran.rust.stderr);
    ran
}

fn told(ran: &Run) -> String {
    assert_eq!(ran.rust.status, 0, "a fault in the hook never refuses a launch: {}", ran.rust.stderr);
    let document: Value = serde_json::from_str(&ran.rust.stdout).expect("the agent is given a document");
    document["hookSpecificOutput"]["additionalContext"].as_str().expect("context").to_string()
}

#[test]
fn an_unreadable_capability_table_passes_and_says_so() {
    let mut sides = pair(&|_| {});
    for side in &mut sides {
        let nowhere = at(side, "no-table");
        side.env.set("CLAUDE_KIT_LADDER_ROOT", &nowhere);
    }
    let told = told(&launch(&sides));
    assert!(told.contains("dispatch-job"), "{told}");
}

#[test]
fn an_unreachable_database_passes_and_says_so() {
    let mut sides = pair(&|_| {});
    for side in &mut sides {
        // A folder where the database file should be.
        let folder = at(side, "repo/.ai");
        side.env.set("CLAUDE_KIT_DB", &folder);
    }
    let ran = launch(&sides);
    // The JavaScript reads the item files, so it still judges what the database would have named.
    assert!(ran.javascript.stderr.contains("(id: dispatch-escalation)"), "{}", ran.javascript.stderr);
    let told = told(&ran);
    assert!(told.contains("the work-item database did not answer"), "{told}");
}
