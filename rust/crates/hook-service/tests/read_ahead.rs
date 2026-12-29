//! Which sessions the service reads ahead for: one at its first event unless that is the prompt, and at a start those
//! seen within the hour.

use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use hook_core::testing::{TempDir, TestCall};
use hook_landed_notice::pending::pending;
use hook_service::ahead::{Ahead, LOG, SESSIONS};
use kit_base::Env;
use serde_json::{json, Value};

const HOUR: i64 = 60 * 60 * 1000;
const NOW: i64 = 1_800_000_000_000;

struct Service(TempDir);

impl Service {
    fn ahead(&self) -> Ahead {
        Ahead::on(&self.0.path(""), &self.0.path("kit"), &Env::from_process())
    }

    fn saw(&self, ahead: &Ahead, session: &str, event: &str, at: i64) {
        let payload = json!({ "hook_event_name": event, "session_id": session, "transcript_path": self.0.path(&format!("{session}.jsonl")) });
        ahead.saw(&TestCall::new(payload).cwd(&self.0.path("repo")).now_ms(at).build());
    }

    /// The sessions read ahead so far, once there are `count` of them.
    fn read(&self, count: usize) -> Vec<String> {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let log = fs::read_to_string(self.0.path(LOG)).unwrap_or_default();
            let mut read: Vec<String> = log.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()).filter_map(|line| line["session"].as_str().map(str::to_string)).collect();
            if read.len() >= count || Instant::now() > until {
                read.sort();
                return read;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

fn git(dir: &str, args: &[&str]) {
    let mut all = vec!["-C", dir, "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
    all.extend_from_slice(args);
    let done = std::process::Command::new("git").args(all).output().expect("git");
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

#[test]
fn a_look_asks_git_about_a_live_sessions_repo_before_its_prompt_does() {
    let service = Service(TempDir::new("refs-look"));
    service.0.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    let repo = service.0.path("repo");
    for args in [&["init", "-q", "-b", "main"][..], &["add", "."], &["commit", "-q", "-m", "seed"], &["remote", "add", "origin", "nowhere"], &["update-ref", "refs/remotes/origin/main", "HEAD"], &["commit", "-q", "--allow-empty", "-m", "local"]] {
        git(&repo, args);
    }
    let ahead = service.ahead();
    // A prompt reads for itself, so only the look can have asked git.
    service.saw(&ahead, "asked", "UserPromptSubmit", NOW);
    ahead.look(NOW).expect("a look starts").join().expect("the look ends");
    assert!(ahead.look(NOW + 1).is_none(), "not again at once");

    let env = Env::from_process().for_event();
    let root = kit_base::paths::git_root(&repo, &env);
    let asked = env.starts() + env.shared_starts();
    let found = pending(&root, 0, &env, &mut json!({}), &|shas| shas);
    assert_eq!((found.len(), env.starts() + env.shared_starts() - asked), (1, 0));
}

/// Long past any row's evidence date, so the stale-table notice speaks of the kit's own table.
const LATE: i64 = 2_000_000_000_000;

#[test]
fn a_commit_to_the_kit_costs_the_next_prompt_no_git_and_a_changed_table_is_still_noticed() {
    let temp = TempDir::new("table-look");
    let checkout = temp.path("checkout");
    // The published copy is named after its commit, which makes the table be read from the checkout's HEAD.
    let kit = temp.path("abcdef0");
    let commit = |file: &str, text: &str| {
        temp.write(&format!("checkout/{file}"), text);
        git(&checkout, &["add", "."]);
        git(&checkout, &["commit", "-q", "-m", file]);
    };
    let own = |name: &str| fs::read_to_string(format!("{}/../../../{name}", env!("CARGO_MANIFEST_DIR"))).expect("the kit's own file");
    let tables = [".ai/config.yml", ".ai/model-lineup.json"];
    temp.write("checkout/keep", "");
    git(&checkout, &["init", "-q", "-b", "main"]);
    for name in tables {
        temp.write(&format!("abcdef0/{name}"), &own(name));
        commit(name, &own(name));
    }
    temp.write("game/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    git(&temp.path("game"), &["init", "-q"]);
    temp.write("registry.json", &json!({ "projects": { "claude-kit": checkout }, "excluded": [] }).to_string());

    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_REGISTRY", &temp.path("registry.json"));
    let ahead = Ahead::on(&temp.path(""), &kit, &env);
    // Whether the notice speaks to a session not told before, and the programs its prompt started.
    let prompt = |session: &str| {
        let system = |name: &str| std::env::var(name).unwrap_or_default();
        let check = *hook_riders::CHECKS.iter().find(|check| check.name() == "capability-stale-notice").expect("the notice");
        let call = TestCall::new(json!({ "hook_event_name": "UserPromptSubmit", "session_id": session, "prompt": "go on" }))
            .cwd(&temp.path("game"))
            .env("PATH", &system("PATH"))
            .env("SystemRoot", &system("SystemRoot"))
            .env("HOME", &temp.path("home"))
            .env("USERPROFILE", &temp.path("home"))
            .env("CLAUDE_KIT_REGISTRY", &temp.path("registry.json"))
            .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
            .kit_root(&kit)
            .now_ms(LATE)
            .build();
        let spoke = format!("{:?}", check.run(&call).expect("the check runs")).contains("capability table");
        (spoke, call.env.starts() + call.env.shared_starts())
    };
    let mut now = NOW;
    let mut look = || {
        now += HOUR;
        ahead.look(now).expect("a look starts").join().expect("the look ends");
    };

    assert!(prompt("first").0, "the table as it stands is out of date");
    commit("notes.md", "nothing of the table");
    look();
    assert_eq!(prompt("unrelated"), (true, 0), "another file's commit is read in the background");

    for name in tables {
        commit(name, &own(name).replace("2026-", "2034-"));
    }
    assert!(!prompt("changed").0, "noticed at once, with no look between");
    for name in tables {
        commit(name, &own(name));
    }
    look();
    assert_eq!(prompt("changed-back"), (true, 0));
}

#[test]
fn a_session_is_read_ahead_at_its_first_event_and_again_by_the_next_service() {
    let service = Service(TempDir::new("read-ahead"));
    let first = service.ahead();
    service.saw(&first, "asked", "UserPromptSubmit", NOW);
    service.saw(&first, "worked", "PreToolUse", NOW);
    service.saw(&first, "worked", "PostToolUse", NOW);
    service.saw(&first, "old", "PreToolUse", NOW - 2 * HOUR);
    assert_eq!(service.read(2), ["old", "worked"], "once each, and a prompt that came first reads for itself");

    let kept = fs::read_to_string(service.0.path(SESSIONS)).expect("the sessions are kept");
    assert!(kept.contains("asked") && kept.contains("worked"), "{kept}");

    fs::remove_file(service.0.path(LOG)).expect("the log");
    service.ahead().start(NOW + 1);
    assert_eq!(service.read(2), ["asked", "worked"], "the one two hours old is not read");

    fs::remove_file(service.0.path(LOG)).expect("the log");
    service.ahead().start(NOW + 2 * HOUR);
    thread::sleep(Duration::from_millis(100));
    assert_eq!(service.read(0), Vec::<String>::new(), "none is live two hours on");
}
