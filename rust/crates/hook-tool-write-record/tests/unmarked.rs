//! A landed edit takes its mark away, and one that finds none is logged.

use hook_core::testing::{TempDir, TestCall};
use hook_core::Call;
use hook_tool_write_record::CHECK;
use kit_base::Clock;
use kit_broker::lock::hostname;
use kit_broker::slots::admitted_edit::{is_marked, mark, MARK_S};
use kit_broker::slots::iso_time::iso_string;
use kit_broker::slots::write_window::Place;
use serde_json::{json, Value};

const WRITER: &str = "s|a";

fn game(is_adopted: bool) -> TempDir {
    let temp = TempDir::new("unmarked");
    assert!(std::process::Command::new("git").args(["init", "-q"]).arg(temp.path("repo")).status().unwrap().success());
    if is_adopted {
        temp.write("repo/.ai/config.yml", "");
    }
    temp.write("repo/Cargo.toml", "[package]\nname = \"game\"\n");
    temp.write("repo/src/lib.rs", "y();\n");
    temp.write("repo/README.md", "y\n");
    temp
}

fn landing(temp: &TempDir, file: &str) -> Call {
    let input = json!({ "file_path": temp.path(&format!("repo/{file}")), "old_string": "x", "new_string": "y" });
    let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Edit", "session_id": "s", "agent_id": "a", "tool_input": input });
    let mut call = TestCall::new(payload).cwd(&temp.path("repo"));
    for name in ["PATH", "PATHEXT", "SystemRoot"] {
        if let Ok(value) = std::env::var(name) {
            call = call.env(name, &value);
        }
    }
    let folders = [("CLAUDE_KIT_TURN_STATE", "state"), ("CLAUDE_KIT_BUILD_SLOT_DIR", "slots"), ("CLAUDE_KIT_REAP_STAMP_DIR", "kit"), ("USERPROFILE", "home"), ("HOME", "home")];
    folders.into_iter().fold(call, |call, (name, folder)| call.env(name, &temp.path(folder))).build()
}

fn lines(temp: &TempDir) -> Vec<Value> {
    let days = std::fs::read_dir(temp.path("kit/build-log")).into_iter().flatten().flatten();
    days.flat_map(|day| std::fs::read_to_string(day.path()).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect::<Vec<_>>()).collect()
}

#[test]
fn an_edit_that_lands_with_its_mark_takes_it_away_and_leaves_no_line() {
    for is_adopted in [true, false] {
        let temp = game(is_adopted);
        let call = landing(&temp, "src/lib.rs");
        let (file, at) = (temp.path("repo/src/lib.rs"), Place { cwd: &call.cwd, env: &call.env });
        let now = Clock::system().now_ms;
        mark(&file, WRITER, now, at).unwrap();
        assert!(is_marked(&file, WRITER, now, at));
        CHECK.run(&call).unwrap();
        assert!(!is_marked(&file, WRITER, now, at), "a build would wait for an edit that has landed");
        assert_eq!(lines(&temp), Vec::<Value>::new());
    }
}

#[test]
fn an_edit_that_lands_after_its_mark_lapsed_is_logged_with_the_build_it_met() {
    let temp = game(true);
    let repo = temp.path("repo");
    let hold = json!({ "host": hostname(), "pid": std::process::id(), "writer": "o|x", "scope": [repo], "ts": iso_string(Clock::system().now_ms), "cwd": repo, "label": "cargo test" });
    temp.write("slots/slot-000", &hold.to_string());
    let call = landing(&temp, "src/lib.rs");
    mark(&temp.path("repo/src/lib.rs"), WRITER, Clock::system().now_ms - MARK_S * 1000, Place { cwd: &call.cwd, env: &call.env }).unwrap();
    assert!(CHECK.run(&call).unwrap().faults.is_empty());
    let [line] = lines(&temp).try_into().expect("one line");
    assert_eq!((&line["kind"], &line["outcome"], &line["file"]), (&json!("edit"), &json!("landed without a mark"), &json!("src/lib.rs")));
    assert_eq!((&line["agent"], &line["build"]["command"]), (&json!("a"), &json!("cargo test")));
    CHECK.run(&landing(&temp, "README.md")).unwrap();
    assert_eq!(lines(&temp).len(), 1, "no build reads it");
}
