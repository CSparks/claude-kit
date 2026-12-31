//! The port against the JavaScript on a project with something due, at a session start and at a stop, and the cost of
//! an ordinary stop.

#[path = "../../hook-reply-rules/tests/stop_fixture/mod.rs"]
mod stop_fixture;

use std::sync::atomic::{AtomicU32, Ordering};

use hook_core::testing::TestCall;
use hook_core::{Budget, Call, Check, Verdict};
use hook_housekeeping::{Housekeeping, CHECK};
use hook_parity::{compare, Report, Side};
use kit_background_facts::{Facts, Job};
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

const JAVASCRIPT_SWEEP: &str = "node <kit>/scripts/build-sweep.mjs";

/// The check once its background work is done: what the JavaScript waits for is then in its place in the list. The sweep it
/// names is given the JavaScript's name.
struct Informed;

impl Check for Informed {
    fn name(&self) -> &'static str {
        CHECK.name()
    }

    fn check_id(&self) -> &'static str {
        CHECK.check_id()
    }

    fn run(&self, call: &Call) -> Verdict {
        static INLINE: Facts = Facts::starting_with(Job::run);
        let check = Housekeeping { facts: &INLINE };
        check.run(call)?;
        let mut answer = check.run(call)?;
        answer.printed = answer.printed.replace(kit_broker::builds::status::COMMAND, JAVASCRIPT_SWEEP);
        Ok(answer)
    }
}

/// Outputs are compared before files, so a difference in these files means the outputs agree.
fn only_files_differ(report: &Report) {
    if let Err(why) = &report.verdict {
        // The JavaScript caches the ticket heads it read from the files; the port reads the database.
        assert!(why.contains("differs: kit.sqlite") || why.contains("differs: cache/ticket-heads-"), "{why}");
    }
}

fn agreed(event: &str) {
    only_files_differ(&compare(&Informed, seed, |side| payload(event, side)));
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
        &Informed,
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
    only_files_differ(&report);
}

/// Every ticket in review is one more to look at, and a kit repo holds more than a hundred.
#[test]
fn a_stop_beside_a_long_review_queue_costs_little_and_starts_nothing() {
    const IN_REVIEW: usize = 150;
    static UNSTARTED: Facts = Facts::starting_with(|_| {});
    let side = Side::new("cost");
    for n in 0..IN_REVIEW {
        let body = "A paragraph of the ticket's text.\n".repeat(200);
        side.write(&format!("repo/.ai/tickets/KIT-T{}-x.md", n + 10), &format!("---\nid: KIT-T{}\ntype: bug\nstatus: review\ntitle: Loader\nuat: required\n---\n{body}", n + 10));
    }
    seed(&side);
    let call = side.env.iter().fold(TestCall::new(payload("Stop", &side)).cwd(&side.repo), |call, (name, value)| call.env(name, value));
    call.assert_within(&Housekeeping { facts: &UNSTARTED }, Budget::ORDINARY).expect("a stop");
}

/// Starts at most 30 programs, each of which ends by itself.
#[test]
fn git_counts_the_unpushed_commits_once_after_a_ref_moved() {
    static RUNS: AtomicU32 = AtomicU32::new(0);
    static COUNTED: Facts = Facts::starting_with(|job| {
        RUNS.fetch_add(1, Ordering::Relaxed);
        job.run();
    });
    let side = Side::new("unpushed");
    seed(&side);
    let git = |args: &[&str]| side.git(&[&["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"], args].concat());
    let now = std::cell::Cell::new(kit_base::Clock::system().now_ms);
    // The first stop after a change learns nothing; the next has the count, and no later one asks again.
    let three_stops = || {
        let (runs, told) = (RUNS.load(Ordering::Relaxed), [(); 3].map(|()| {
            now.set(now.get() + 10_000);
            let call = side.env.iter().fold(TestCall::new(payload("Stop", &side)).cwd(&side.repo), |call, (name, value)| call.env(name, value));
            let mut call = call.now_ms(now.get()).build();
            call.env = call.env.for_event();
            let answer = Housekeeping { facts: &COUNTED }.run(&call).expect("a stop");
            assert_eq!(call.env.starts(), 0);
            answer.printed.contains("3 unpushed commit(s)")
        }));
        (RUNS.load(Ordering::Relaxed) - runs, told)
    };
    let remote = format!("{}/remote.git", side.dir);
    git(&["init", "-q", "--bare", &remote]);
    git(&["remote", "add", "origin", &remote]);
    assert_eq!(three_stops(), (1, [false, false, false]));
    git(&["commit", "-q", "--allow-empty", "-m", "two"]);
    git(&["commit", "-q", "--allow-empty", "-m", "three"]);
    assert_eq!(three_stops(), (1, [false, true, true]), "after a commit");
    git(&["pack-refs", "--all"]);
    assert_eq!(three_stops(), (1, [false, true, true]), "with packed refs");
    git(&["push", "-q", "origin", "HEAD:refs/heads/main"]);
    assert_eq!(three_stops(), (1, [false, false, false]), "after a push");
    git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    assert_eq!(three_stops(), (1, [false, true, true]), "with the remote's branch forgotten");
    git(&["fetch", "-q", "origin"]);
    assert_eq!(three_stops(), (1, [false, false, false]), "after a fetch");
}
