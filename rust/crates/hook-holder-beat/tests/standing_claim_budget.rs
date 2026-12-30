//! What git is asked about a file another session's ledger holds: nothing for the agent's own claim carried into a
//! new session while HEAD is where the claim was made, and once per HEAD after it moves.

use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_core::Budget;
use hook_holder_beat::CHECK;
use kit_base::paths::git_root_of_file;
use kit_base::Env;
use kit_store::checkout_holder::{Beat, Claim, Holders};
use kit_store::frameworks::turn_writes::record_session_path;
use kit_store::turn_state::TurnStore;
use serde_json::json;

const AGENT: &str = "me";
const REL: &str = "a.rs";
const GIT_RUNS_MS: u32 = 5_000;

fn git(dir: &str, args: &[&str]) -> String {
    let identity = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"];
    let done = std::process::Command::new("git").args(identity).args(args).current_dir(dir).output().expect("git");
    assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8_lossy(&done.stdout).trim().to_string()
}

/// A repo where session "old", agent `writer`, wrote `REL` and has not committed it.
fn written(name: &str, writer: &str) -> (TempDir, String, String) {
    let temp = TempDir::new(name);
    let file = temp.write("repo/a.rs", "x();\n");
    let repo = temp.path("repo");
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "one"]);
    temp.write("repo/a.rs", "y();\n");

    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_TURN_STATE", &temp.path("state"));
    let tree = git_root_of_file(&file, &env);
    let turns = TurnStore { dir: temp.path("state"), uid: None, dry_run: false };
    record_session_path(&turns, &tree, REL, "old", &env);
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let holders = Holders { dir: temp.path("holders") };
    holders.beat(&Beat { tree: &tree, session: "old", label: "writer", agent: writer, origin: &tree, edited: REL, now_ms: TEST_NOW_MS });
    holders.claim_file(&Claim { tree: &tree, session: "old", agent: writer, label: "writer", rel: REL, head: &head, now_ms: TEST_NOW_MS });
    (temp, repo, file)
}

fn edit(temp: &TempDir, repo: &str, file: &str, starts: u32) {
    assert_eq!(refusal(temp, repo, file, starts), None);
}

fn refusal(temp: &TempDir, repo: &str, file: &str, starts: u32) -> Option<String> {
    // Several git calls of a debug build take longer than the check's time budget; their number is what is asked of them.
    let ms = if starts > 1 { GIT_RUNS_MS } else { CHECK.budget().ms };
    edit_call(temp, repo, file, "").assert_within(CHECK, Budget { starts, ms }).unwrap().refusal
}

/// The edit of `file` that is the call `first` of the transcript at `transcript`.
fn edit_call(temp: &TempDir, repo: &str, file: &str, transcript: &str) -> TestCall {
    let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_use_id": "first", "transcript_path": transcript, "session_id": "new", "agent_id": AGENT, "tool_input": { "file_path": file } });
    let mut call = TestCall::new(payload).cwd(repo);
    for name in ["PATH", "PATHEXT", "SystemRoot"] {
        if let Ok(value) = std::env::var(name) {
            call = call.env(name, &value);
        }
    }
    call.env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
        .env("CLAUDE_KIT_HOLDERS_DIR", &temp.path("holders"))
        .env("CLAUDE_KIT_BUILD_SLOT_DIR", &temp.path("slots"))
        .env("USERPROFILE", &temp.path("home"))
        .env("HOME", &temp.path("home"))
}

/// KIT-T2572: git is asked whether another writer's file is still uncommitted once, not again for every edit of it while
/// neither the file nor HEAD has changed.
#[test]
fn another_writers_uncommitted_change_is_asked_about_once_while_it_stands() {
    let (temp, repo, file) = written("holder-beat-standing", "other");
    for starts in [2, 0, 0] {
        assert!(refusal(&temp, &repo, &file, starts).expect("uncommitted").contains("KIT-T1114"));
    }
    // Put back as committed, it is asked about afresh and lets the edit through: each of its three readers asks twice.
    temp.write("repo/a.rs", "x();\n");
    edit(&temp, &repo, &file, 6);
}

/// The paths asked for the first edit of a message that writes `files` new files, in a tree of many writers and behind
/// nearly as much text as is read of a transcript, so slow work done again for each file reaches the limit of
/// [`TestCall::work`].
fn walks_of_message(files: u32) -> u32 {
    const WRITERS: u32 = 20;
    const SAID_BYTES: usize = 400 * 1024;
    let (temp, repo, _) = written("holder-beat-long-message", AGENT);
    let tree = git_root_of_file(&temp.path("repo/a.rs"), &Env::from_process());
    let holders = Holders { dir: temp.path("holders") };
    for n in 0..WRITERS {
        let (session, rel) = (format!("other{n}"), format!("other{n}.rs"));
        holders.claim_file(&Claim { tree: &tree, session: &session, agent: "", label: "writer", rel: &rel, head: "", now_ms: TEST_NOW_MS });
    }
    let said = json!({ "type": "assistant", "message": { "id": "m1", "content": [{ "type": "text", "text": "word ".repeat(SAID_BYTES / "word ".len()) }] } });
    let calls: String = (0..files)
        .map(|n| {
            let call = if n == 0 { "first".to_string() } else { format!("call{n}") };
            let input = json!({ "file_path": temp.path(&format!("repo/f{n}.rs")) });
            json!({ "type": "assistant", "message": { "id": "m1", "content": [{ "type": "tool_use", "id": call, "name": "Write", "input": input }] } }).to_string() + "\n"
        })
        .collect();
    let transcript = temp.write("agent-me.jsonl", &format!("{said}\n{calls}"));
    let (answer, walks) = edit_call(&temp, &repo, &temp.path("repo/f0.rs"), &transcript).work(CHECK);
    assert_eq!(answer.unwrap().refusal, None);
    walks
}

/// KIT-T2581: the other files of a long message are asked about without a program, and each costs the same few looks at the
/// disk however many there are.
#[test]
fn a_long_message_of_free_files_costs_a_few_looks_for_each() {
    const SHORT: u32 = 2;
    const LONG: u32 = 30;
    const LOOKS_PER_FILE: u32 = 4;
    let (short, long) = (walks_of_message(SHORT), walks_of_message(LONG));
    assert!(long - short <= (LONG - SHORT) * LOOKS_PER_FILE, "{short} paths for {SHORT} files, {long} for {LONG}");
}

#[test]
fn an_agents_own_claim_from_an_earlier_session_starts_nothing_while_head_stands() {
    let (temp, repo, file) = written("holder-beat-own-claim", AGENT);
    edit(&temp, &repo, &file, 0);
}

#[test]
fn an_agents_own_claim_is_asked_about_once_after_head_moves() {
    let (temp, repo, file) = written("holder-beat-own-moved", AGENT);
    git(&repo, &["commit", "-qm", "two", "--allow-empty"]);
    edit(&temp, &repo, &file, 1);
    edit(&temp, &repo, &file, 0);
}

#[test]
fn another_writers_committed_change_is_asked_about_once() {
    let (temp, repo, file) = written("holder-beat-committed", "other");
    git(&repo, &["commit", "-qam", "two"]);
    edit(&temp, &repo, &file, 1);
    edit(&temp, &repo, &file, 0);
}
