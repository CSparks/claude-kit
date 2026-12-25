use hook_parity::{check_cases, tool_call};
use hook_python_stdin_gate::CHECK;
use serde_json::json;

#[test]
fn the_port_answers_as_the_hook_does() {
    let commands = ["python <<'EOF'\nEOF", "python3 -", "git status", "echo 1 | python3", "python x.py", "cd x && command python3 -u -"];
    let mut cases: Vec<_> = commands.iter().map(|command| tool_call("Bash", json!({ "command": command }))).collect();
    cases.push(tool_call("Bash", json!({})));
    let reports = check_cases(CHECK, |_| {}, &cases);
    if cfg!(windows) {
        assert_eq!(reports[1].javascript.status, 2, "the case meant to refuse does");
    }
}
