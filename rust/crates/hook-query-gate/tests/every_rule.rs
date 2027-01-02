//! A call that breaks two rules is refused with both named, each with its accepted form (KIT-T2521).

use hook_core::testing::{TempDir, TestCall};
use hook_query_gate::CHECK;
use serde_json::json;

fn told(command: &str) -> String {
    let temp = TempDir::new("every-rule");
    // This crate's folder: inside an adopted repository.
    let repo = env!("CARGO_MANIFEST_DIR");
    let call = TestCall::new(json!({
        "hook_event_name": "PreToolUse", "tool_name": "Bash", "session_id": "S1", "cwd": repo,
        "tool_input": { "command": command },
    }))
    .cwd(repo)
    .env("CLAUDE_KIT_SEARCH_LOG_DIR", &temp.path("log"))
    .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
    .kit_root("/k");
    let answer = call.run(CHECK).expect("never a fault");
    assert!(answer.is_refusal(), "{command}");
    format!("{answer:?}")
}

#[test]
fn a_scripted_source_edit_chained_with_a_shell_read_names_both_rules() {
    let edits = [
        "python -c \"p='src/gate.rs'; open(p,'w').write(open(p).read())\"; head -n 20 src/judge.rs",
        "python3 - <<'PY'\nfrom pathlib import Path\nPath('src/gate.rs').write_text('x')\nPY\ntail -n 5 src/gate.rs",
        "sed -i s/a/b/ src/gate.rs && tail -n 5 src/gate.rs",
        "head -n 5 src/judge.rs; perl -pi -e s/a/b/ src/gate.rs",
    ];
    for command in edits {
        let text = told(command);
        assert!(text.contains("check-id source-shell-write") && text.contains("with Edit") && text.contains("with Write"), "{command}: {text}");
        assert!(text.contains("Read tool") && text.contains("one-file-search"), "{command}: {text}");
        assert_eq!(hook_core::strictness::check_id_of(&text, ""), "one-file-search", "filed under the first rule: {command}");
    }
}

#[test]
fn a_call_that_edits_no_source_names_only_what_it_breaks() {
    for command in [
        "sed -i s/a/b/ target/x.rs; tail -n 5 src/gate.rs > t.txt; echo x > n.log",
        "python -c \"print(1)\"; tail -n 5 src/gate.rs > t.txt",
        "python -c \"import sys; sys.stdout.write(open('src/gate.rs').read())\"; tail -n 5 src/gate.rs > t.txt",
        "python -c \"open('n.log','w')\"; head -n 5 src/gate.rs > t.txt",
    ] {
        assert!(!told(command).contains("source-shell-write"), "{command}");
    }
}

#[test]
fn two_search_rules_in_one_call_are_both_named() {
    let text = told("grep -rn fn src; tail -n 5 src/gate.rs; echo x > n.log");
    assert!(text.contains("source-discovery") && text.contains("one-file-search"), "{text}");
}
