//! A push while git is slow, as on a loaded machine. This program also stands in for git: a copy of it named `git` waits
//! before the calls it is told to, then runs the real one. It starts at most 45 programs, each ended by the gate's own
//! limit.

use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use hook_core::testing::{TempDir, TestCall};
use hook_upstream_gate::CHECK;
use kit_base::{exec, Env};
use serde_json::json;

const REAL_GIT: &str = "TEST_REAL_GIT";
/// Set when every call waits, not `git remote` alone.
const ALL_SLOW: &str = "TEST_ALL_SLOW";
/// Longer than a loaded PC took, well inside the time a push is given.
const SLOW: Duration = Duration::from_secs(4);
const SLOW_EACH: Duration = Duration::from_secs(2);
/// What a push of a repo with one submodule asks git, each question once.
const QUESTIONS: u32 = 8;
/// What a push that names no remote asks git in a repo with no submodule.
const BARE_QUESTIONS: u32 = 6;

fn as_git(real: &str) -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if std::env::var(ALL_SLOW).is_ok() {
        std::thread::sleep(SLOW_EACH);
    } else if args.first().is_some_and(|sub| sub == "remote") {
        std::thread::sleep(SLOW);
    }
    let code = Command::new(real).args(&args).status().ok().and_then(|ended| ended.code());
    ExitCode::from(code.and_then(|code| u8::try_from(code).ok()).unwrap_or(u8::MAX))
}

/// The refusal ("" for a pass), the time it took and the programs it started.
fn judged(command: &str, repo: &str, env: &Env) -> (String, Duration, u32) {
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } });
    let mut call = TestCall::new(payload).cwd(repo).build();
    call.env = env.counted_apart();
    let started = Instant::now();
    let said = CHECK.run(&call).expect("answered").refusal.unwrap_or_default();
    (said, started.elapsed(), call.env.starts())
}

/// A repo of our own whose submodule `sub` is checked out at the recorded commit, which its remote holds.
fn with_submodule(dir: &TempDir, env: &Env) -> String {
    let (top, sub) = (dir.path("super"), dir.path("super/sub"));
    dir.write("super/sub/a.txt", "a\n");
    let git = |args: &[&str], at: &str| exec::git(&[&["-c", "user.name=t", "-c", "user.email=t@example.invalid"], args].concat(), at, env);
    for at in [&sub, &top] {
        git(&["init", "-q", "-b", "main"], at);
        git(&["remote", "add", "origin", "https://github.com/CSparks/mine.git"], at);
    }
    git(&["add", "a.txt"], &sub);
    git(&["commit", "-q", "-m", "a"], &sub);
    git(&["update-ref", "refs/remotes/origin/main", "HEAD"], &sub);
    git(&["add", "sub"], &top);
    git(&["commit", "-q", "-m", "pin"], &top);
    top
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
    exec::git(&["init", "-q", "-b", "main", &repo], &dir.path(""), &machine);
    exec::git(&["remote", "add", "origin", "https://github.com/CSparks/mine.git"], &repo, &machine);
    exec::git(&["remote", "add", "upstream", "https://github.com/bevyengine/bevy.git"], &repo, &machine);
    let top = with_submodule(&dir, &machine);
    std::fs::create_dir(dir.path("bin")).expect("a folder");
    std::fs::copy(&me, dir.path(&format!("bin/{name}"))).expect("the stand-in");
    let folders = std::iter::once(dir.path("bin").into()).chain(std::env::split_paths(path));
    let slow_first = std::env::join_paths(folders).expect("a PATH");

    let mut env = machine.clone();
    env.set("PATH", slow_first.to_str().expect("text"));
    env.set(REAL_GIT, real.to_str().expect("text"));
    for (command, refused) in [("git push origin main", ""), ("git push upstream main", "to bevyengine/bevy")] {
        let (said, took, _) = judged(command, &repo, &env);
        assert!(if refused.is_empty() { said.is_empty() } else { said.contains(refused) }, "{command}, {took:?}: {said}");
        assert!(took >= SLOW, "the stand-in was not asked");
    }
    println!("a push is judged while git is slow ... ok");

    env.set(ALL_SLOW, "1");
    let mut wrong = Vec::new();
    for (command, at, questions) in [("git push origin main", &top, QUESTIONS), ("git push", &repo, BARE_QUESTIONS)] {
        let (said, took, starts) = judged(command, at, &env);
        println!("{command}: {starts} questions in {took:?}");
        assert_eq!(said, "", "{command}");
        if starts != questions {
            wrong.push(format!("{command}: {starts} questions, not {questions}"));
        }
        if took >= SLOW_EACH * starts {
            wrong.push(format!("{command}: {starts} slow answers were waited for one after the other, {took:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    println!("a push asks git each question once, several at a time ... ok");
    ExitCode::SUCCESS
}
