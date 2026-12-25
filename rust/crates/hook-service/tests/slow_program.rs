//! A Codex call when there is no service and the program that judges never ends. This program also stands in for that one: a
//! copy of it named `hook-service` starts another and both sleep. It starts at most 7 programs; each ends by itself.

use std::io::Write;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};
use std::{fs, thread};

use hook_core::testing::TempDir;
use kit_base::Env;
use serde_json::{json, Value};

const LIMIT: Duration = Duration::from_millis(1500);
/// How long the stand-in runs when nobody ends it.
const SLEEPS: Duration = Duration::from_secs(8);
const OUTLIVED: &str = "TEST_OUTLIVED";
const LAST: &str = "last";

fn stand_in() {
    if std::env::args().nth(1).is_none_or(|arg| arg != LAST) {
        Command::new(std::env::current_exe().expect("this program")).arg(LAST).spawn().expect("the other");
    }
    thread::sleep(SLEEPS);
    fs::write(std::env::var(OUTLIVED).expect("a file"), "").expect("the note");
}

fn main() -> ExitCode {
    let me = std::env::current_exe().expect("this program's path");
    if me.file_stem().is_some_and(|name| name == "hook-service") {
        stand_in();
        return ExitCode::SUCCESS;
    }
    let dir = TempDir::new("slow-program");
    let named = |name: &str| dir.path(&format!("copy/bin/{name}{}", std::env::consts::EXE_SUFFIX));
    dir.write("lease/off", "");
    dir.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    fs::create_dir_all(dir.path("copy/bin")).expect("a folder");
    fs::copy(&me, named("hook-service")).expect("the stand-in");
    fs::copy(env!("CARGO_BIN_EXE_kit-hook"), named("kit-hook")).expect("the program");
    let mut env = Env::from_process();
    for (name, value) in [("CLAUDE_KIT_HOOK_SERVICE_DIR", dir.path("lease")), (OUTLIVED, dir.path("outlived")), ("CLAUDE_KIT_CODEX_LIMIT_MS", LIMIT.as_millis().to_string())] {
        env.set(name, &value);
    }
    // Three hunks, each judged by itself, have the one limit together.
    let patch = "*** Begin Patch\n*** Update File: a\n@@\n-1\n+2\n@@\n-3\n+4\n@@\n-5\n+6\n*** End Patch";
    for (event, says) in [("PreToolUse", "\"deny\""), ("PostToolUse", "\"systemMessage\"")] {
        let payload = json!({ "hook_event_name": event, "session_id": "slow", "tool_name": "apply_patch", "tool_input": { "command": patch }, "cwd": dir.path("repo") });
        let started = Instant::now();
        let mut child = Command::new(named("kit-hook")).arg(event).env_clear().envs(env.iter()).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("it starts");
        child.stdin.take().expect("a pipe").write_all(payload.to_string().as_bytes()).expect("the payload");
        let done = child.wait_with_output().expect("it ends");
        let (took, said) = (started.elapsed(), String::from_utf8_lossy(&done.stdout));
        assert!(took >= LIMIT && took < LIMIT * 3, "{event} took {took:?}: {said}");
        assert!(done.status.success() && serde_json::from_str::<Value>(&said).is_ok() && said.contains(says) && said.contains("took too long"), "{event}: {said}");
    }
    thread::sleep(SLEEPS);
    assert!(!fs::exists(dir.path("outlived")).expect("an answer"), "what the program started lives on");
    println!("a program that never ends is ended, and its call refused, in the one limit ... ok");
    ExitCode::SUCCESS
}
