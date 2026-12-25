//! A sync that nobody is there to answer: git asks nothing and opens no window, and a step that goes on and on is told to the
//! sessions of every project while it lasts. A test starts at most 60 programs, one after another but for the sync under way;
//! the hook that waits ends by itself after 30 seconds.

mod common;

use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use common::{alert, fixture, git, link, NOW_MS};
use hook_core::testing::TestCall;
use hook_core::Answer;
use hook_parity::Side;
use hook_sync_data::{worker, CHECK, LONG_ENV, WORKER_ENV};
use serde_json::json;

const TIME: Duration = Duration::from_secs(20);

/// Puts a script in the data repo's git folder and gives its path as a shell reads it.
fn script(data: &str, name: &str, text: &str) -> String {
    let file = format!("{data}/.git/{name}");
    fs::write(&file, format!("#!/bin/sh\n{text}\n")).expect("script");
    #[cfg(unix)]
    fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("mode");
    file.replace('\\', "/")
}

/// The Stop of a session in `project`. The worker it names is not there, so none runs.
fn stop(side: &Side, project: &str) -> Answer {
    let call = TestCall::new(json!({ "hook_event_name": "Stop", "session_id": "waits", "cwd": project })).cwd(project);
    let call = side.env.iter().fold(call, |call, (name, value)| call.env(name, value));
    call.env(WORKER_ENV, &format!("{}/no-worker.exe", side.dir)).run(CHECK).expect("a verdict")
}

fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < TIME, "{what} in time");
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_sync_asks_for_no_passphrase_no_login_and_no_text() {
    let (project, _side, data, remote, env) = fixture("asks");
    let asked = format!("{}/.git/asked", data.replace('\\', "/"));
    let signer = script(&data, "signer", &format!("echo passphrase >> '{asked}'\nexit 1"));
    git(&data, &["config", "commit.gpgsign", "true"]);
    git(&data, &["config", "gpg.program", &signer]);
    script(&data, "hooks/pre-commit", &format!("echo \"$GIT_SEQUENCE_EDITOR $GIT_TERMINAL_PROMPT $GCM_INTERACTIVE $SSH_ASKPASS_REQUIRE [$SSH_ASKPASS]\" > '{asked}.env'"));
    let mut env = env;
    env.set("SSH_ASKPASS", "a-window");
    worker::run(&project, &env, NOW_MS);
    assert!(!Path::new(&asked).exists(), "the key's passphrase was asked for");
    assert_eq!(fs::read_to_string(format!("{asked}.env")).unwrap_or_default().trim(), "true 0 never never []");
    assert_eq!(git(&remote, &["log", "-1", "--format=%s"]), "sync: workflow data (projects/one)");
}

#[test]
fn a_step_that_never_ends_is_told_to_every_project_while_it_lasts() {
    let (project, side, data, remote, mut env) = fixture("hangs");
    let go = format!("{}/.git/go", data.replace('\\', "/"));
    script(&data, "hooks/pre-commit", &format!("n=0\nwhile [ ! -f '{go}' ] && [ $n -lt 300 ]; do sleep 0.1; n=$((n+1)); done"));
    let other = format!("{}/other", side.dir);
    fs::create_dir_all(&other).expect("other project");
    git(&other, &["init", "-q", "-b", "main"]);
    link(&format!("{data}/projects/two"), &format!("{other}/.ai"));
    env.set(LONG_ENV, "300");

    thread::scope(|scope| {
        let sync = scope.spawn(|| worker::run(&project, &env, NOW_MS));
        until("the alert", || alert(&side).contains("git commit"));
        for (project, name) in [(&project, "its own project"), (&other, "another project")] {
            // Each project's first Stop is held, and the next is told.
            let first = stop(&side, project).refusal.unwrap_or_default();
            assert!(first.contains("`git commit`") && first.contains("minute") && first.contains("index.lock"), "{name}: {first}");
            let second = stop(&side, project);
            assert!(second.refusal.is_none() && second.notes.contains("`git commit`"), "{name}: {second:?}");
        }
        assert!(!sync.is_finished(), "the step was left to run");
        fs::write(&go, "").expect("go");
    });
    assert_eq!(git(&remote, &["log", "-1", "--format=%s"]), "sync: workflow data (projects/one)");
    assert!(!alert(&side).contains("git commit"), "{}", alert(&side));
    let after = stop(&side, &other);
    assert!(!format!("{after:?}").contains("`git commit`"), "it is over: {after:?}");
}
