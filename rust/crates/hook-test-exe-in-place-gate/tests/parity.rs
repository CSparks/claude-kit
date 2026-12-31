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
fn an_ordinary_command_is_left_at_once() {
    let dir = TempDir::new("test-exe");
    for command in ["git status", "cargo test -p x", "ls -la src/", "echo done"] {
        let call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } }))
            .cwd(&dir.path(""));
        assert_eq!(call.assert_within(CHECK, Budget::ORDINARY).expect("runs"), Answer::pass(), "{command}");
    }
}
