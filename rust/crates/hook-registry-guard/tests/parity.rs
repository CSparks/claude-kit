//! Where both ways see the same write they refuse alike. The shell rule differs by design (the module's doc), so only
//! the file tools are compared to the byte and the shell calls by their exit status.

use hook_parity::{check_cases, compare, tool_call};
use hook_registry_guard::CHECK;
use serde_json::json;

const FILE: &str = "/home/a/.claude/claude-kit-projects.json";

#[test]
fn the_file_tools_answer_as_the_hook_does() {
    let cases = [
        tool_call("Write", json!({ "file_path": FILE, "content": "{}" })),
        tool_call("Edit", json!({ "file_path": FILE, "old_string": "a", "new_string": "b" })),
        tool_call("Write", json!({ "file_path": "a.json", "content": "{}" })),
        tool_call("Bash", json!({ "command": "git status" })),
        tool_call("Bash", json!({})),
    ];
    let reports = check_cases(CHECK, |_| {}, &cases);
    assert_eq!(reports[0].javascript.status, 2, "the case meant to refuse does");
}

#[test]
fn a_plain_shell_write_is_refused_by_both_and_a_read_by_neither() {
    for (command, status) in [
        (format!("echo x > {FILE}"), 2),
        (format!("cp a.json {FILE}"), 2),
        (format!("sed -i s/a/b/ {FILE}"), 2),
        (format!("cat {FILE}"), 0),
        (format!("grep key {FILE}"), 0),
    ] {
        let fields = tool_call("Bash", json!({ "command": command }));
        let report = compare(CHECK, |_| {}, |side| {
            let mut payload = fields.clone();
            payload["cwd"] = json!(side.repo);
            payload
        });
        assert_eq!((report.javascript.status, report.rust.status), (status, status), "{command}");
    }
}
