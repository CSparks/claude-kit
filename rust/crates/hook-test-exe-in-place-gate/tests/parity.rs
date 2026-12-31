//! The port against hooks/test-exe-in-place-gate.mjs, over a build folder CTest names a program in.

use hook_core::testing::{TempDir, TestCall};
use hook_core::{Answer, Budget};
use hook_parity::{Pair, Side};
use hook_test_exe_in_place_gate::CHECK;
use serde_json::json;

fn seed(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    side.write("repo/build/CMakeCache.txt", "x\n");
    side.write("repo/build/tests/CMakeFiles/Foo.dir/x", "x\n");
    side.write("repo/build/CTestTestfile.cmake", "subdirs(\"tests\")\n");
    side.write("repo/build/tests/CTestTestfile.cmake", "add_test([=[Foo]=] \"Debug/Foo.exe\")\n");
    side.write("repo/build/tests/Debug/Foo.exe", "x");
}

#[test]
fn the_port_answers_as_the_hook_does() {
    let cases = [
        ("build/tests/Debug/Foo.exe", 2),
        ("cd build/tests/Debug && ./Foo.exe --gtest_filter=a.b", 2),
        ("build/tests/Debug/Foo.exe --list-tests", 0),
        ("cmake --build build --config Debug", 0),
        ("ls build/tests/Debug/", 0),
    ];
    let pair = Pair::new(seed);
    for (command, status) in cases {
        let report = pair.compare(CHECK, |side| {
            json!({
                "hook_event_name": "PreToolUse", "session_id": "S1", "cwd": side.repo, "tool_name": "Bash",
                "tool_input": { "command": command },
            })
        });
        assert_eq!(report.javascript.status, status, "{command}: {}", report.javascript.stderr);
        report.assert_passes();
    }
}

#[test]
#[cfg(windows)]
fn a_published_kit_names_its_own_program_which_passes() {
    let dir = TempDir::new("test-exe-kit");
    dir.write("kit/bin/kit-build.exe", "");
    dir.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    dir.write("repo/build/CMakeCache.txt", "x\n");
    dir.write("repo/build/tests/CMakeFiles/Foo.dir/x", "x\n");
    dir.write("repo/build/CTestTestfile.cmake", "subdirs(\"tests\")\n");
    dir.write("repo/build/tests/CTestTestfile.cmake", "add_test([=[Foo]=] \"Debug/Foo.exe\")\n");
    dir.write("repo/build/tests/Debug/Foo.exe", "x");
    dir.write("repo/.git/HEAD", "ref: refs/heads/main\n");
    dir.write("repo/.git/objects/.keep", "");
    dir.write("repo/.git/refs/.keep", "");
    let ask = |command: &str| {
        let payload = json!({ "hook_event_name": "PreToolUse", "session_id": "S1", "tool_name": "Bash", "tool_input": { "command": command } });
        TestCall::new(payload).cwd(&dir.path("repo")).kit_root(&dir.path("kit")).run(CHECK).expect("runs")
    };
    let refused = format!("{:?}", ask("build/tests/Debug/Foo.exe name"));
    let program = dir.path("kit/bin/kit-build.exe").replace('\\', "/");
    assert!(refused.contains(&program) && refused.contains("run-copy") && !refused.contains("node "), "{refused}");
    assert_eq!(ask(&format!("\"{program}\" run-copy \"build/tests/Debug/Foo.exe\" name")), Answer::pass());
}

#[test]
fn a_write_claude_code_asks_about_is_refused_in_a_kit_project_unless_the_mode_asks_nothing() {
    let dir = TempDir::new("asked-writes");
    dir.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    dir.write("repo/.git/HEAD", "ref: refs/heads/main\n");
    dir.write("repo/.git/objects/.keep", "");
    dir.write("repo/.git/refs/.keep", "");
    dir.write("plain/a.txt", "");
    let ask = |folder: &str, mode: &str, command: &str| {
        let payload = json!({ "hook_event_name": "PreToolUse", "session_id": "S1", "permission_mode": mode, "tool_name": "Bash", "tool_input": { "command": command } });
        TestCall::new(payload).cwd(&dir.path(folder)).run(CHECK).expect("runs").refusal.unwrap_or_default()
    };
    let copy = "cp target/debug/examples/a.exe target/debug/examples/a-r2.exe";
    // The fields hooks/service-module/module.js sends before a call: no permission mode among them.
    let removed = format!("cd {}; rm -f target/debug/a.exe; echo done", dir.path("repo").replace('\\', "/"));
    let sent = json!({ "session_id": "S1", "transcript_path": "/t/s1.jsonl", "cwd": dir.path("repo"), "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": removed }, "tool_use_id": "t1" });
    let live = TestCall::new(sent).cwd(&dir.path("repo")).run(CHECK).expect("runs");
    assert!(live.is_refusal(), "a call that names no mode: {live:?}");
    let refused = ask("repo", "auto", copy);
    assert!(refused.contains("build-folder-program") && refused.contains("target/debug/examples/a-r2.exe") && refused.contains("target/run/"), "{refused}");
    assert_eq!(ask("repo", "auto", "mkdir -p target/run && cp target/debug/examples/a.exe target/run/a-r2.exe"), "");
    assert_eq!(ask("repo", "bypassPermissions", copy), "", "a mode that asks nothing");
    assert_eq!(ask("plain", "auto", copy), "", "no project of the kit");
}

#[test]
fn an_ordinary_command_is_left_at_once() {
    let dir = TempDir::new("test-exe");
    for command in ["git status", "cargo test -p x", "ls -la src/", "echo done"] {
        let call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } }))
            .cwd(&dir.path(""));
        assert_eq!(call.assert_within(CHECK, Budget::ORDINARY).expect("runs"), Answer::pass(), "{command}");
    }
}
