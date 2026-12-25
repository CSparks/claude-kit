//! The sync on a temporary data repo with a bare remote: only the project's subtree is committed and pushed, a push
//! that does not land holds the next Stop, and a Stop with nothing changed starts nothing.

use std::path::Path;
use std::process::Command;

use hook_core::testing::TestCall;
use hook_core::Budget;
use hook_parity::Side;
use hook_sync_data::{worker, CHECK, WORKER_ENV};
use kit_base::Env;
use serde_json::{json, Value};

const NOW_MS: i64 = 1_800_000_000_000;

fn git(dir: &str, args: &[&str]) -> String {
    let ran = Command::new("git").args(["-C", dir]).args(args).output().expect("git");
    assert!(ran.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&ran.stderr));
    String::from_utf8_lossy(&ran.stdout).trim().to_string()
}

/// A project whose `.ai` is its own subtree of a data repo with a bare remote.
fn fixture(label: &str) -> (String, Side, String, String, Env) {
    let side = Side::new(label);
    let project = format!("{}/project", side.dir);
    std::fs::create_dir_all(&project).expect("project");
    git(&project, &["init", "-q", "-b", "main"]);
    let data = format!("{}/data", side.dir);
    let remote = format!("{}/remote.git", side.dir);
    let store = format!("{data}/projects/one");
    std::fs::create_dir_all(&store).expect("store");
    std::fs::create_dir_all(format!("{data}/projects/two")).expect("other store");
    std::fs::create_dir_all(&remote).expect("remote");
    git(&remote, &["init", "-q", "--bare", "-b", "main"]);
    git(&data, &["init", "-q", "-b", "main"]);
    for (name, value) in [("user.name", "t"), ("user.email", "t@t"), ("commit.gpgsign", "false"), ("core.autocrlf", "false")] {
        git(&data, &["config", name, value]);
    }
    std::fs::write(format!("{store}/config.yml"), "ids:\n  key: \"ONE\"\n").expect("config");
    git(&data, &["add", "-A"]);
    git(&data, &["commit", "-q", "-m", "seed"]);
    git(&data, &["remote", "add", "origin", &remote]);
    git(&data, &["push", "-q", "-u", "origin", "main"]);
    link(&store, &format!("{project}/.ai"));
    std::fs::write(format!("{store}/SESSION.md"), "state\n").expect("session");
    std::fs::write(format!("{data}/projects/two/theirs.md"), "in flight\n").expect("other project");
    let env = side.env.iter().fold(Env::default(), |mut env, (name, value)| {
        env.set(name, value);
        env
    });
    (project, side, data, remote, env)
}

#[cfg(windows)]
fn link(target: &str, at: &str) {
    let windows = |p: &str| p.replace('/', "\\");
    let made = Command::new("cmd").args(["/c", "mklink", "/J", &windows(at), &windows(target)]).output().expect("mklink");
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
}

#[cfg(unix)]
fn link(target: &str, at: &str) {
    std::os::unix::fs::symlink(target, at).expect("link");
}

fn stop(side: &Side, project: &str) -> TestCall {
    let payload: Value = json!({ "hook_event_name": "Stop", "session_id": "sync", "cwd": project });
    let call = side.env.iter().fold(TestCall::new(payload).cwd(project), |call, (name, value)| call.env(name, value));
    call.env(WORKER_ENV, env!("CARGO_BIN_EXE_kit-sync-data"))
}

#[test]
fn only_the_projects_subtree_is_committed_and_pushed() {
    let (project, _side, data, remote, env) = fixture("sync");
    worker::run(&project, &env, NOW_MS);
    assert_eq!(git(&remote, &["log", "-1", "--format=%s"]), "sync: workflow data (projects/one)");
    assert_eq!(git(&remote, &["show", "--name-only", "--format=", "HEAD"]), "projects/one/SESSION.md");
    assert!(git(&data, &["status", "--porcelain"]).contains("projects/two/"));
}

#[test]
fn a_push_that_does_not_land_holds_the_next_stop() {
    let (project, side, data, _remote, env) = fixture("refused");
    git(&data, &["remote", "set-url", "origin", &format!("{}/gone.git", side.dir)]);
    worker::run(&project, &env, NOW_MS);
    let answer = stop(&side, &project).run(CHECK).expect("a verdict");
    let text = answer.refusal.expect("held");
    assert!(text.contains("DATA SYNC FAILED (fetch): 1 commit(s)"), "{text}");
    assert!(Path::new(&format!("{}/.claude/data-sync/alert.txt", side.env.get("HOME").unwrap_or(""))).exists());
}

#[test]
fn a_stop_starts_the_worker_only_after_a_change() {
    let (project, side, _data, remote, _env) = fixture("started");
    stop(&side, &project).run(CHECK).expect("a verdict");
    // The worker runs off the reply's path; its receipt is what the next Stop says.
    let mut said = String::new();
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if git(&remote, &["log", "-1", "--format=%s"]).starts_with("sync:") {
            break;
        }
    }
    for _ in 0..50 {
        said = stop(&side, &project).run(CHECK).expect("a verdict").notes;
        if !said.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(said, "[sync-data] committed + pushed claude-kit-data\n");
}

#[test]
fn an_unchanged_store_starts_no_program() {
    let (project, side, _data, remote, _env) = fixture("quiet");
    hydrate(&side, &project);
    stop(&side, &project).run(CHECK).expect("first");
    // The receipt is left once the run that covers the store has ended.
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if !stop(&side, &project).run(CHECK).expect("waiting").notes.is_empty() {
            break;
        }
    }
    assert!(git(&remote, &["log", "-1", "--format=%s"]).starts_with("sync:"));
    let budget = Budget { ms: 200, starts: 0 };
    assert!(budget.ms >= CHECK.budget().ms);
    stop(&side, &project).assert_within(CHECK, budget).expect("nothing changed");
}

#[test]
fn a_commit_that_keeps_failing_holds_one_stop() {
    let (project, side, data, _remote, env) = fixture("hooked");
    std::fs::write(format!("{data}/.git/hooks/pre-commit"), "#!/bin/sh\necho refused by the repo\nexit 1\n").expect("hook");
    #[cfg(unix)]
    std::fs::set_permissions(format!("{data}/.git/hooks/pre-commit"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("mode");
    worker::run(&project, &env, NOW_MS);
    let first = stop(&side, &project).run(CHECK).expect("a verdict").refusal.unwrap_or_default();
    assert!(first.contains("commit FAILED") && first.contains("refused by the repo"), "{first}");
    worker::run(&project, &env, NOW_MS);
    let second = stop(&side, &project).run(CHECK).expect("a verdict");
    assert!(second.refusal.is_none() && second.notes.contains("commit FAILED"), "{second:?}");
}

fn hydrate(side: &Side, project: &str) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/hydrate-db.mjs");
    let db = format!("{}/kit.sqlite", side.dir);
    let ran = Command::new("node").arg(script).args(["--root", project, "--db", &db]).output().expect("node");
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
}
