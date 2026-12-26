//! A session in a repo with no `.ai` reads a named file of a repo that has one (KIT-T2412): the service judges the
//! command by the folder its `cd` chose.

mod common;

use common::Service;
use hook_core::Call;
use serde_json::{json, Value};

fn no_tickets(_: &Call, _: &[Value]) -> Vec<String> {
    Vec::new()
}

/// `C:\a` as Git Bash writes it, `/c/a`.
fn posix(path: &str) -> String {
    let slashed = path.replace('\\', "/");
    match slashed.split_once(":/") {
        Some((drive, rest)) => format!("/{}/{rest}", drive.to_ascii_lowercase()),
        None => slashed,
    }
}

#[test]
fn a_line_read_after_a_cd_into_an_adopted_repo_is_refused() {
    let service = Service::start(no_tickets);
    service.dir.write("bare/src/lib.rs", "x\n");
    assert!(kit_base::exec::git_try(&["init", "-q"], &service.dir.path("bare"), &kit_base::Env::from_process()).ok);
    let repo = posix(&service.dir.path("repo"));
    let status = |command: &str| {
        let payload = json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "agent_id": "a1", "cwd": service.dir.path("bare"),
            "tool_name": "Bash", "tool_input": { "command": command } });
        let reply = service.send("bare", &payload).unwrap();
        let refused = reply["stderr"].as_str().unwrap().contains("a line-range read of a named file");
        assert_eq!(refused, reply["status"] != 0, "only this gate refuses here: {reply}");
        reply["status"].as_i64().unwrap()
    };
    let mut wrong = Vec::new();
    for read in ["sed -n 1,40p src/lib.rs", "cat src/lib.rs | head -40", "head -3 src/lib.rs"] {
        for command in [format!("cd {repo}; {read}"), format!("cd {repo} && {read}"), format!("cd {repo}; ls; {read}; q show KIT-T1 | head -5")] {
            if status(&command) == 0 {
                wrong.push(command);
            }
        }
        assert_eq!(status(read), 0, "a repo with no .ai is not judged: {read}");
    }
    assert!(wrong.is_empty(), "passed: {wrong:#?}");
}
