//! A push while git is slow, as on a loaded machine. This program also stands in for git: a copy of it named `git` waits
//! before `git remote`, then runs the real one. It starts at most 12 programs, each ended by the gate's own limit.

use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use hook_core::testing::{TempDir, TestCall};
use hook_upstream_gate::CHECK;
use kit_base::{exec, Env};
use serde_json::json;

const REAL_GIT: &str = "TEST_REAL_GIT";
/// Longer than a loaded PC took, well inside the time a push is given.
const SLOW: Duration = Duration::from_secs(4);

fn as_git(real: &str) -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|sub| sub == "remote") {
        std::thread::sleep(SLOW);
    }
    let code = Command::new(real).args(&args).status().ok().and_then(|ended| ended.code());
    ExitCode::from(code.and_then(|code| u8::try_from(code).ok()).unwrap_or(u8::MAX))
}

fn main() -> ExitCode {
    let me = std::env::current_exe().expect("this program's path");
    if me.file_stem().is_some_and(|name| name == "git") {
        return as_git(&std::env::var(REAL_GIT).expect("the real git"));
    }
    let machine = Env::from_process();
    let path = machine.get("PATH").expect("a PATH");
    let name = format!("git{}", std::env::consts::EXE_SUFFIX);
    let real = std::env::split_paths(path).map(|dir| dir.join(&name)).find(|file| file.is_file()).expect("git on the PATH");

    let dir = TempDir::new("upstream-slow-git");
    let repo = dir.path("repo");
    exec::git(&["init", "-q", &repo], &dir.path(""), &machine);
    exec::git(&["remote", "add", "origin", "https://github.com/CSparks/mine.git"], &repo, &machine);
    exec::git(&["remote", "add", "upstream", "https://github.com/bevyengine/bevy.git"], &repo, &machine);
    std::fs::create_dir(dir.path("bin")).expect("a folder");
    std::fs::copy(&me, dir.path(&format!("bin/{name}"))).expect("the stand-in");
    let folders = std::iter::once(dir.path("bin").into()).chain(std::env::split_paths(path));
    let slow_first = std::env::join_paths(folders).expect("a PATH");

    let mut env = machine.clone();
    env.set("PATH", slow_first.to_str().expect("text"));
    env.set(REAL_GIT, real.to_str().expect("text"));
    for (command, refused) in [("git push origin main", ""), ("git push upstream main", "to bevyengine/bevy")] {
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } });
        let mut call = TestCall::new(payload).cwd(&repo).build();
        call.env = env.clone();
        let started = Instant::now();
        let said = CHECK.run(&call).expect("answered").refusal.unwrap_or_default();
        let took = started.elapsed();
        assert!(if refused.is_empty() { said.is_empty() } else { said.contains(refused) }, "{command}, {took:?}: {said}");
        assert!(took >= SLOW, "the stand-in was not asked");
    }
    println!("a push is judged while git is slow ... ok");
    ExitCode::SUCCESS
}
