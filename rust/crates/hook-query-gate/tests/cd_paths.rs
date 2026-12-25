//! A search of a file named relative to a folder the command's own `cd` chose (KIT-T2343).

use hook_core::testing::{TempDir, TestCall};
use hook_query_gate::CHECK;
use serde_json::json;

/// `C:\a b` as Git Bash writes it, `/c/a b`.
fn posix(path: &str) -> String {
    let slashed = path.replace('\\', "/");
    match slashed.split_once(":/") {
        Some((drive, rest)) => format!("/{}/{rest}", drive.to_ascii_lowercase()),
        None => slashed,
    }
}

#[test]
fn a_file_outside_every_repo_is_read_through_a_cd_that_surely_ran() {
    let temp = TempDir::new("query-gate-cd");
    // This crate's folder: inside an adopted repository.
    let repo = env!("CARGO_MANIFEST_DIR");
    temp.write("outside biz/n50.md", "x\n");
    let cd = format!("cd \"{}\"", posix(&temp.path("outside biz")));
    let grep = r#"grep -oE 'https?://[^ )>\"]+' n50.md"#;
    let refused = |command: String| {
        let call = TestCall::new(json!({
            "hook_event_name": "PreToolUse", "tool_name": "Bash", "session_id": "S1", "cwd": repo,
            "tool_input": { "command": command },
        }))
        .cwd(repo)
        .env("CLAUDE_KIT_SEARCH_LOG_DIR", &temp.path("log"))
        .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"));
        call.run(CHECK).expect("never a fault").is_refusal()
    };
    let reported = format!("{cd}; {grep} | sort -u | head -60; ls ../biz-photos-1");
    assert!(!refused(reported), "the reported command");
    for got_through in [format!("ls |\n{cd}; {grep}"), format!("false &&\n{cd}; {grep}"), grep.to_string()] {
        assert!(refused(got_through.clone()), "{got_through:?}");
    }
}
