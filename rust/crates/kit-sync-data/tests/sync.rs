//! The sync on a temporary data repo with a bare remote: only the project's subtree is committed and pushed, a push
//! that does not land holds the next Stop, and a Stop with nothing changed starts nothing. A test starts at most 120
//! programs, one after another; each ends by itself, and one the sync starts within a minute.

use std::path::Path;
use std::process::Command;

use hook_core::testing::TestCall;
use hook_core::{Answer, Budget};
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

/// How many programs a Stop starts, and its answer. The worker it names is not there, so none runs.
fn starts(side: &Side, project: &str) -> (u32, Answer) {
    let mut call = stop(side, project).env(WORKER_ENV, &format!("{}/no-worker.exe", side.dir)).build();
    call.env = call.env.for_event();
    let answer = CHECK.run(&call).expect("a verdict");
    (call.env.starts(), answer)
}

fn alert(side: &Side) -> String {
    std::fs::read_to_string(format!("{}/.claude/data-sync/alert.txt", side.env.get("HOME").unwrap_or(""))).unwrap_or_default()
}

#[test]
fn a_failed_sync_is_not_recorded_and_stands_in_the_alert_until_a_good_one() {
    let (project, side, data, remote, env) = fixture("retried");
    hydrate(&side, &project);
    starts(&side, &project);
    git(&data, &["remote", "set-url", "origin", &format!("{}/gone.git", side.dir)]);
    worker::run(&project, &env, NOW_MS);
    assert!(alert(&side).contains("DATA SYNC FAILED (fetch)"), "{}", alert(&side));
    let (started, answer) = starts(&side, &project);
    assert!(started == 1 && answer.refusal.is_some(), "with nothing changed since, the next Stop says it and tries again: {answer:?}");

    git(&data, &["remote", "set-url", "origin", &remote]);
    worker::run(&project, &env, NOW_MS);
    assert!(git(&remote, &["log", "-1", "--format=%s"]).starts_with("sync:"));
    assert_eq!((alert(&side).as_str(), starts(&side, &project).0), ("", 0));
}

#[test]
fn a_failure_to_commit_stands_in_the_alert_and_another_projects_sync_leaves_it() {
    let (project, side, data, _remote, env) = fixture("alert");
    std::fs::write(format!("{data}/.git/index.lock"), "").expect("a lock");
    worker::run(&project, &env, NOW_MS);
    assert!(alert(&side).contains("commit FAILED") && alert(&side).contains(&format!("(project {})", project.replace('\\', "/"))), "{}", alert(&side));
    std::fs::remove_file(format!("{data}/.git/index.lock")).expect("unlocked");

    let other = format!("{}/other", side.dir);
    std::fs::create_dir_all(&other).expect("other project");
    git(&other, &["init", "-q", "-b", "main"]);
    link(&format!("{data}/projects/two"), &format!("{other}/.ai"));
    worker::run(&other, &env, NOW_MS);
    assert!(alert(&side).contains("commit FAILED"), "{}", alert(&side));
    worker::run(&project, &env, NOW_MS);
    assert_eq!(alert(&side), "");
}

/// Sets a file's time to long before this machine started.
fn before_the_start(file: &str) {
    let file = std::fs::File::options().write(true).open(file).expect("the file");
    file.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000)).expect("a time");
}

#[test]
fn a_power_cut_in_the_middle_of_taking_in_the_remote_loses_nothing_and_needs_no_person() {
    let (project, side, data, remote, env) = fixture("cut");
    let store = format!("{data}/projects/one");
    std::fs::write(format!("{store}/log.jsonl"), "{\"n\":0}\n").expect("log");
    std::fs::write(format!("{store}/a.md"), "one\n").expect("file");
    worker::run(&project, &env, NOW_MS);
    let other = format!("{}/other", side.dir);
    git(&side.dir, &["clone", "-q", "-c", "core.autocrlf=false", &remote, &other]);
    for (name, value) in [("user.name", "t"), ("user.email", "t@t")] {
        git(&other, &["config", name, value]);
    }
    for (name, text) in [("log.jsonl", "{\"n\":0}\n{\"n\":\"remote\"}\n"), ("a.md", "two\n"), ("theirs.md", "t\n")] {
        std::fs::write(format!("{other}/projects/one/{name}"), text).expect("file");
    }
    git(&other, &["add", "-A"]);
    git(&other, &["commit", "-q", "-m", "theirs"]);
    git(&other, &["push", "-q"]);

    // A local commit is there; git had written some of the incoming files, and neither its index nor the branch.
    std::fs::write(format!("{store}/log.jsonl"), "{\"n\":0}\n{\"n\":\"local\"}\n").expect("log");
    git(&data, &["add", "projects/one"]);
    git(&data, &["commit", "-q", "-m", "ours"]);
    std::fs::write(format!("{store}/a.md"), "two\n").expect("an incoming file");
    for lock in ["index.lock", "HEAD.lock", "refs/heads/main.lock"] {
        std::fs::write(format!("{data}/.git/{lock}"), "").expect("a lock");
        before_the_start(&format!("{data}/.git/{lock}"));
    }
    worker::run(&project, &env, NOW_MS);
    assert_eq!(alert(&side), "");
    let show = |name: &str| git(&remote, &["show", &format!("main:projects/one/{name}")]);
    assert_eq!([show("a.md"), show("theirs.md")], ["two", "t"]);
    assert!(["remote", "local"].iter().all(|from| show("log.jsonl").contains(from)), "{}", show("log.jsonl"));
    assert_eq!(git(&data, &["rev-parse", "HEAD"]), git(&remote, &["rev-parse", "main"]));
}

#[test]
fn a_file_a_power_cut_emptied_or_filled_with_zeros_is_never_synced() {
    let (project, side, data, remote, env) = fixture("zeros");
    worker::run(&project, &env, NOW_MS);
    let before = git(&remote, &["rev-parse", "main"]);
    for left in ["sta\0\0\0", ""] {
        std::fs::write(format!("{data}/projects/one/SESSION.md"), left).expect("a damaged file");
        worker::run(&project, &env, NOW_MS);
        assert!(alert(&side).contains("projects/one/SESSION.md"), "{}", alert(&side));
        assert_eq!([git(&remote, &["rev-parse", "main"]), git(&data, &["rev-parse", "HEAD"])], [before.clone(), before.clone()]);
    }
}

#[test]
fn a_worker_that_cannot_start_is_said_again_after_one_that_did_and_drops_no_refusal() {
    let (project, side, data, _remote, env) = fixture("start");
    git(&data, &["remote", "set-url", "origin", &format!("{}/gone.git", side.dir)]);
    worker::run(&project, &env, NOW_MS);
    let (_, first) = starts(&side, &project);
    assert!(first.refusal.is_some() && first.faults.len() == 1, "{first:?}");
    assert!(alert(&side).contains("did not start"), "{}", alert(&side));
    assert!(starts(&side, &project).1.faults.is_empty(), "a repeat stands in the alert alone");
    stop(&side, &project).run(CHECK).expect("a start that works");
    assert_eq!(starts(&side, &project).1.faults.len(), 1);
}

#[test]
fn a_file_the_database_does_not_hold_and_a_commit_left_unpushed_start_a_sync() {
    let (project, side, data, _remote, env) = fixture("missed");
    let store = format!("{data}/projects/one");
    std::fs::create_dir_all(format!("{store}/red-by-design")).expect("folder");
    std::fs::write(format!("{store}/red-by-design/a.md"), "one\n").expect("file");
    hydrate(&side, &project);
    let settle = || {
        assert_eq!(starts(&side, &project).0, 1);
        worker::run(&project, &env, NOW_MS);
        starts(&side, &project).0
    };
    assert_eq!(settle(), 0, "a store that was just synced");
    for file in ["reopened.jsonl", "red-by-design/a.md"] {
        std::fs::write(format!("{store}/{file}"), "changed since\n").expect("file");
        assert_eq!(settle(), 0, "{file}");
    }
    git(&data, &["add", "projects/two"]);
    git(&data, &["commit", "-q", "-m", "of another session"]);
    assert_eq!(settle(), 0, "a commit somebody left unpushed");
}

#[test]
fn a_database_that_cannot_answer_is_said_once_and_the_worker_looks() {
    let (project, side, _data, _remote, _env) = fixture("no-db");
    let (started, first) = starts(&side, &project);
    assert!(started == 1 && first.notes.contains("could not check"), "{first:?}");
    let (started, second) = starts(&side, &project);
    assert!(started == 1 && second.notes.is_empty(), "{second:?}");
}

fn hydrate(side: &Side, project: &str) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/hydrate-db.mjs");
    let db = format!("{}/kit.sqlite", side.dir);
    let ran = Command::new("node").arg(script).args(["--root", project, "--db", &db]).output().expect("node");
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
}
