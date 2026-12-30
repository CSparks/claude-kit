//! A session start in the kit's own repo while every program is slow: it waits for none, and the session's next event tells
//! what they found, once. This program also stands in for those programs: a copy under their names sleeps and fails. It
//! starts at most 8 programs, each of which ends by itself within `SLOW`.

use std::process::{Command, ExitCode};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_core::Budget;
use hook_housekeeping::Housekeeping;
use kit_background_facts::{Facts, Job};
use kit_base::Env;
use serde_json::json;

const STANDS_IN_FOR: [&str; 4] = ["git", "powershell", "pkill", "schtasks"];
const SLOW: Duration = Duration::from_secs(1);
const SESSION: &str = "slow";
/// No process has this id, so its publish is dead.
const DEAD_COPY: &str = ".kit-verify-ab12-999999999";

static WAITING: Mutex<Vec<Job>> = Mutex::new(Vec::new());
static HELD: Facts = Facts::starting_with(|job| waiting().push(job));

fn waiting() -> std::sync::MutexGuard<'static, Vec<Job>> {
    WAITING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The kit's checkout with a dead publish copy beside it, and the sealed runtime the hook runs from.
fn kit(dir: &TempDir) -> TestCall {
    for (file, text) in [
        ("repo/.git/HEAD", "ref: refs/heads/main\n"),
        ("repo/.git/objects/info/packs", ""),
        ("repo/.git/refs/heads/.keep", ""),
        ("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n"),
        ("repo/.ai/notes/KIT-N001.md", "---\nid: KIT-N001\n---\n"),
        ("repo/rust/published-programs.json", "{}"),
        ("abcdef0/.ai/config.yml", "ids:\n  key: \"KIT\"\n"),
        ("home/.claude/keep", ""),
        (&format!("{DEAD_COPY}/a.txt"), ""),
    ] {
        dir.write(file, text);
    }
    let (repo, db) = (dir.path("repo"), dir.path("kit.sqlite"));
    let registry = dir.write("registry.json", &json!({ "projects": { "claude-kit": repo } }).to_string());
    let hydrate = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/hydrate-db.mjs");
    let ran = Command::new("node").arg(hydrate).args(["--root", &repo, "--db", &db]).output().expect("node");
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));

    std::fs::create_dir(dir.path("bin")).expect("a folder");
    let me = std::env::current_exe().expect("this program's path");
    for name in STANDS_IN_FOR {
        std::fs::copy(&me, dir.path(&format!("bin/{name}{}", std::env::consts::EXE_SUFFIX))).expect("the stand-in");
    }
    let start = json!({ "hook_event_name": "SessionStart", "source": "startup", "session_id": SESSION, "cwd": repo });
    let machine = Env::from_process();
    let call = machine.iter().fold(TestCall::new(start), |call, (name, value)| call.env(name, value));
    let home = dir.path("home");
    [
        ("PATH", dir.path("bin")),
        ("HOME", home.clone()),
        ("USERPROFILE", home),
        ("CLAUDE_KIT_DB", db),
        ("CLAUDE_KIT_REGISTRY", registry),
        ("CLAUDE_KIT_TURN_STATE", dir.path("state")),
    ]
    .iter()
    .fold(call.kit_root(&dir.path("abcdef0")), |call, (name, value)| call.env(name, value))
}

fn main() -> ExitCode {
    let me = std::env::current_exe().expect("this program's path");
    if me.file_stem().is_some_and(|name| STANDS_IN_FOR.iter().any(|one| name == *one)) {
        std::thread::sleep(SLOW);
        return ExitCode::FAILURE;
    }
    let dir = TempDir::new("housekeeping-slow");
    let call = kit(&dir);
    let copy = dir.path(DEAD_COPY);
    let answer = call.assert_within(&Housekeeping { facts: &HELD }, Budget::ORDINARY).expect("a start");
    assert!(answer.faults.is_empty(), "{answer:?}");
    assert!(std::path::Path::new(&copy).exists(), "the start itself removes nothing");

    let jobs = std::mem::take(&mut *waiting());
    assert!(!jobs.is_empty(), "nothing looks for it");
    jobs.into_iter().for_each(Job::run);
    let told = HELD.news(SESSION, TEST_NOW_MS).join("\n");
    assert!(told.contains(&format!("Removed 1 dead publish scratch copy beside the repo ({DEAD_COPY})")), "{told}");
    assert!(told.contains("BUILD STORAGE LIMITS ARE ONLY REPORTED"), "{told}");
    assert!(told.contains("WEEKLY MODEL REASSESSMENT DUE (never run)"), "{told}");
    assert!(!std::path::Path::new(&copy).exists());
    assert_eq!(HELD.news(SESSION, TEST_NOW_MS), [""; 0], "it is told once");
    println!("a session start waits for no program ... ok");
    ExitCode::SUCCESS
}
