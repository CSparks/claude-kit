//! A search inside a quoted substitution that has quotes of its own is judged as the same search outside it.

use hook_core::testing::{TempDir, TestCall};
use hook_query_gate::JUDGE as CHECK;
use serde_json::json;

/// This crate's folder: inside an adopted repository.
const REPO: &str = env!("CARGO_MANIFEST_DIR");

/// The refusal's text, empty when the command passes.
fn refusal(command: &str) -> String {
    let temp = TempDir::new("query-gate-nested");
    let call = TestCall::new(json!({
        "hook_event_name": "PreToolUse", "tool_name": "Bash", "session_id": "S1", "cwd": REPO,
        "tool_input": { "command": command },
    }))
    .cwd(REPO)
    .env("CLAUDE_KIT_SEARCH_LOG_DIR", &temp.path("log"))
    .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"));
    call.run(CHECK).expect("never a fault").refusal.unwrap_or_default()
}

#[test]
fn a_filter_of_a_commands_own_output_passes_inside_quotes() {
    for command in [
        r#"for w in armory clay; do echo "$w: $(q code "$w" --path crates -l 2>&1 | grep -c rhai) scripts"; done"#,
        r#"for r in 1 2; do R=$(builds --result $r 2>&1); echo "== $(echo "$R" | grep -aE "^run |ended" | cut -c1-260)"; done"#,
        r#"ls "$(cygpath "$(rustc --print sysroot)")/bin" | grep -i std"#,
        r#"for f in /c/none/a.txt /c/none/b.txt; do echo "$f: $(grep -c "x" "$f")"; done"#,
        r#"echo "$(q code "x" 2>&1 | grep -c `echo "y"`)""#,
        r#"echo "`q code "x" 2>&1 | grep -c "y"`""#,
    ] {
        assert_eq!(refusal(command), "", "{command}");
    }
}

#[test]
fn a_search_of_files_is_refused_inside_quotes_as_outside() {
    for (command, id) in [
        (r#"echo "found: $(grep -rn "fn main" src)""#, "source-discovery"),
        (r#"echo "$(echo "$(grep -rn "fn main" src)")""#, "source-discovery"),
        (r#"echo "n: $(grep -c "fn" src/lib.rs)""#, "one-file-search"),
        (r#"for f in src/*.rs; do echo "$f: $(grep -c "fn" "$f")"; done"#, "source-discovery"),
        (r#"for f in src/*.rs; do x=$(echo "$(grep -c "fn" "$f")"); done"#, "source-discovery"),
        (r#"x=$(grep -rn main src); echo "$(q code "$x")""#, "source-discovery"),
        (r#"grep -rn "$(q code "x")" src"#, "source-discovery"),
        (r#"echo "$(cd /; ls "x")"; tail -n 5 src/lib.rs"#, "one-file-search"),
        (r#"echo "$(grep -rn "BLOCK" .ai/tickets/)""#, "store-grep"),
        (r#"echo "$(grep -rn "fn main" src `echo "x"`)""#, "source-discovery"),
        (r#"echo "$(echo "a" `grep -rn "fn main" src`)""#, "source-discovery"),
        (r#"echo "`grep -rn "fn main" src`""#, "source-discovery"),
        (r#"echo "$(echo "a" `echo \`grep -rn "fn main" src\``)""#, "source-discovery"),
        (r#"grep -rn "$(q code "x" `echo y`)" src"#, "source-discovery"),
    ] {
        let said = refusal(command);
        assert!(said.contains(id) && !said.contains("cannot be judged"), "{command}\n{said}");
    }
    let unread = refusal(r#"grep -rn "$(q code "x" $'y')" src"#);
    assert!(unread.contains("cannot be judged"), "{unread}");
}
