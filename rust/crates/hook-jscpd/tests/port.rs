#[path = "../../hook-edit-rules/tests/compare/mod.rs"]
mod compare;

use compare::{both, on_file};
use hook_core::testing::{TempDir, TestCall};
use hook_core::Check;
use hook_jscpd::CHECK;
use hook_parity::Side;
use serde_json::{json, Value};

fn seed(side: &Side) {
    side.write("repo/README.md", "# x\n");
    side.write("repo/node_modules/x/y.js", "var a = 1;\n");
    side.write("repo/app.ts", "export const a = 1;\n");
}

#[test]
fn skipped_files_and_a_lone_file_answer_as_the_hook_does() {
    for file in ["README.md", "node_modules/x/y.js", "app.ts", "absent.ts"] {
        let event = |side: &Side| on_file(side, "PostToolUse", "Write", file, json!({ "content": "x" }));
        let compared = both(CHECK, seed, &[&event as &dyn Fn(&Side) -> Value]);
        assert_eq!(compared.differs, None, "{file}");
    }
}

#[test]
fn a_file_it_is_not_about_and_a_machine_without_jscpd_start_nothing() {
    let temp = TempDir::new("jscpd");
    for name in ["a.md", "a.json", "a.ts"] {
        let file = temp.write(name, "x");
        let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Write", "tool_input": { "file_path": file } });
        let call = TestCall::new(payload).env("PATH", &temp.path("nothing")).env("HOME", &temp.path("home")).env("USERPROFILE", &temp.path("home"));
        let built = call.build();
        CHECK.run(&built).unwrap();
        assert_eq!(built.env.starts(), 0, "{name}");
    }
}
