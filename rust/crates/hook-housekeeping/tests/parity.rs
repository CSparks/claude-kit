//! The port against the JavaScript on a project with something due, at a session start and at a stop, and the cost of
//! an ordinary stop.

#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use hook_core::testing::TestCall;
use hook_core::Budget;
use hook_housekeeping::CHECK;
use hook_parity::{compare, Side};
use serde_json::{json, Value};

fn seed(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    side.write("repo/.ai/tickets/KIT-T1-old.md", "---\nid: KIT-T1\ntype: bug\nstatus: review\ntitle: Loader\nupdated: 2020-01-01\n---\nbody\n");
    side.write("repo/.ai/tickets/KIT-T2-stuck.md", "---\nid: KIT-T2\ntype: bug\nstatus: doing\ntitle: Saver\nupdated: 2020-01-01\n---\nbody\n");
    side.write("repo/src/a.rs", "fn a() {}\n");
    side.git(&["add", "-A"]);
    side.git(&["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "commit", "-q", "-m", "seed"]);
    stop_fixture::hydrate(side, &side.repo);
}

fn payload(event: &str, side: &Side) -> Value {
    json!({ "hook_event_name": event, "session_id": "parity", "cwd": side.repo })
}

/// Outputs are compared before files, so a difference in the database's own files means the outputs agree.
fn agreed(event: &str) {
    let report = compare(CHECK, seed, |side| payload(event, side));
    if let Err(why) = &report.verdict {
        // The JavaScript caches the ticket heads it read from the files; the port reads the database.
        assert!(why.contains("differs: kit.sqlite") || why.contains("differs: cache/ticket-heads-"), "{why}");
    }
}

#[test]
fn a_session_start_lists_what_the_javascript_lists() {
    agreed("SessionStart");
}

#[test]
fn a_stop_says_what_the_javascript_says() {
    agreed("Stop");
}

/// Every review stamped a moment ago, the doc review by the key the JavaScript gives the repo.
#[test]
fn a_session_start_with_fresh_stamps_lists_what_the_javascript_lists() {
    let report = compare(
        CHECK,
        |side| {
            seed(side);
            let touch = "const [lib, repo] = process.argv.slice(1); const { touchDocReview } = await import(lib); touchDocReview(repo);";
            let lib = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../hooks/lib/doc-review.mjs");
            let lib = format!("file:///{}", lib.to_string_lossy().replace('\\', "/").trim_start_matches('/'));
            let ran = std::process::Command::new("node")
                .args(["--input-type=module", "-e", touch, &lib, &side.repo])
                .env_clear()
                .envs(side.env.iter())
                .output()
                .expect("node");
            assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
            side.write("home/.claude/.maintenance-last-reviewed", "");
            side.write("home/.claude/context-budget.json", "{\"reviewed\": \"2099-01-01\"}");
        },
        |side| payload("SessionStart", side),
    );
    if let Err(why) = &report.verdict {
        assert!(why.contains("differs: kit.sqlite") || why.contains("differs: cache/ticket-heads-"), "{why}");
    }
}

#[test]
fn an_ordinary_stop_starts_one_program() {
    let side = Side::new("cost");
    seed(&side);
    let call = side.env.iter().fold(TestCall::new(payload("Stop", &side)).cwd(&side.repo), |call, (name, value)| call.env(name, value));
    // The count of unpushed commits is one `git log`.
    call.assert_within(CHECK, Budget { ms: 500, starts: 1 }).expect("a stop");
}

/// Starts at most 30 programs, each of which ends by itself.
#[test]
fn a_stop_asks_git_again_only_after_a_ref_moved() {
    let side = Side::new("unpushed");
    seed(&side);
    let git = |args: &[&str]| side.git(&[&["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"], args].concat());
    let stop = || {
        let mut call = side.env.iter().fold(TestCall::new(payload("Stop", &side)).cwd(&side.repo), |call, (name, value)| call.env(name, value)).build();
        call.env = call.env.for_event();
        let answer = CHECK.run(&call).expect("a stop");
        (call.env.starts(), answer.printed.contains("3 unpushed commit(s)"))
    };
    let remote = format!("{}/remote.git", side.dir);
    git(&["init", "-q", "--bare", &remote]);
    git(&["remote", "add", "origin", &remote]);
    assert_eq!([stop(), stop()], [(1, false), (0, false)]);
    git(&["commit", "-q", "--allow-empty", "-m", "two"]);
    git(&["commit", "-q", "--allow-empty", "-m", "three"]);
    assert_eq!([stop(), stop()], [(2, true), (0, true)], "after a commit");
    git(&["pack-refs", "--all"]);
    assert_eq!([stop(), stop()], [(2, true), (0, true)], "with packed refs");
    git(&["push", "-q", "origin", "HEAD:refs/heads/main"]);
    assert_eq!([stop(), stop()], [(1, false), (0, false)], "after a push");
    git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    assert_eq!(stop(), (2, true), "with the remote's branch forgotten");
    git(&["fetch", "-q", "origin"]);
    assert_eq!([stop(), stop()], [(1, false), (0, false)], "after a fetch");
}
