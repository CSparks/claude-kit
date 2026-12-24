//! Several writers in one checkout: whose change is whose.

mod fixture;

use std::time::Duration;

use fixture::{blames, payload, Repo, SESSION};

const HAND: &str = "export const a = 9;\n";
const WRITER: &str = "node scratch.js";
const CHECKER: &str = "tools/meshkit-check.exe script.txt";
const CONFIRM_LAG: Duration = Duration::from_millis(200);

#[test]
fn another_writers_confirmed_edit_is_spared_and_the_hand_write_beside_it_is_not() {
    let repo = Repo::new("beside");
    let answer = repo.run(SESSION, WRITER, || {
        repo.edit("OTHER|", "src/b.mjs", "export const b = 9;\n");
        repo.write("src/a.mjs", HAND);
    });
    assert!(blames(&answer, "src/a.mjs") && !blames(&answer, "src/b.mjs"), "{answer:?}");
    assert_eq!(repo.flagged(SESSION), ["src/a.mjs"]);
}

#[test]
fn a_rewrite_after_another_writers_edit_is_the_calls() {
    let repo = Repo::new("over");
    let answer = repo.run(SESSION, WRITER, || {
        repo.edit("OTHER|", "src/a.mjs", "export const a = 7;\n");
        repo.write("src/a.mjs", HAND);
    });
    assert!(blames(&answer, "src/a.mjs"), "{answer:?}");
}

#[test]
fn an_unconfirmed_prediction_of_the_callers_own_excuses_nothing() {
    let repo = Repo::new("own");
    let answer = repo.run(SESSION, WRITER, || {
        repo.predict("S1|", "src/a.mjs", HAND);
        repo.write("src/a.mjs", HAND);
    });
    assert!(blames(&answer, "src/a.mjs"), "{answer:?}");
}

#[test]
fn a_record_of_other_content_and_a_stale_confirmation_excuse_nothing() {
    let forged = Repo::new("forged");
    let answer = forged.run(SESSION, WRITER, || {
        forged.write("src/a.mjs", HAND);
        forged.confirm("OTHER|", "src/a.mjs", "something else", 0);
    });
    assert!(blames(&answer, "src/a.mjs"), "{answer:?}");

    let stale = Repo::new("stale");
    stale.confirm("OTHER|", "src/a.mjs", HAND, 10_000);
    let id = stale.id();
    let _ = stale.call(payload("PreToolUse", "Bash", SESSION, "", &id, WRITER), &[]);
    std::thread::sleep(Duration::from_millis(300));
    stale.write("src/a.mjs", HAND);
    let later = stale.call(payload("PostToolUse", "Bash", SESSION, "", &id, WRITER), &[]);
    assert!(blames(&later, "src/a.mjs"), "{later:?}");
}

/// Lane Y's Edit is predicted before lane X's call begins and confirmed while X's Post waits.
fn lagged(confirm: bool, landed: &str) -> (Repo, hook_core::Answer) {
    let repo = Repo::new("lagged");
    repo.predict("ORCH|laneY", "src/a.mjs", HAND);
    let id = repo.id();
    let _ = repo.call(payload("PreToolUse", "Bash", "ORCH", "laneX", &id, CHECKER), &[]);
    repo.write("src/a.mjs", landed);
    let turns = repo.turns();
    let root = repo.root.clone();
    let recorder = std::thread::spawn(move || {
        std::thread::sleep(CONFIRM_LAG);
        if confirm {
            kit_store::tool_writes::record_tool_write(&turns, &root, "src/a.mjs", &kit_store::tool_writes::hash_of(HAND.as_bytes()), fixture::now_ms(), "ORCH|laneY", false);
        }
    });
    let answer = repo.call(payload("PostToolUse", "Bash", "ORCH", "laneX", &id, CHECKER), &[("CLAUDE_KIT_WRITE_SETTLE_MS", "3000")]);
    recorder.join().expect("recorder");
    (repo, answer)
}

#[test]
fn a_confirmation_that_lags_is_waited_for() {
    let (repo, answer) = lagged(true, HAND);
    assert_eq!(answer.refusal, None, "{answer:?}");
    assert!(repo.flagged("ORCH").is_empty());
}

#[test]
fn an_edit_nothing_confirms_leaves_the_file_to_the_call() {
    let (repo, answer) = lagged(false, HAND);
    assert!(blames(&answer, "src/a.mjs"), "{answer:?}");
    assert_eq!(repo.flagged("ORCH"), ["src/a.mjs"]);
}

#[test]
fn a_shell_rewrite_is_blamed_even_as_the_confirmation_lands() {
    let (_, answer) = lagged(true, "export const a = 5;\n");
    assert!(blames(&answer, "src/a.mjs"), "{answer:?}");
}

#[test]
fn two_calls_running_at_once_keep_their_own_flags() {
    let repo = Repo::new("two");
    let pre = |agent: &str, id: &str, command: &str| repo.call(payload("PreToolUse", "Bash", SESSION, agent, id, command), &[]);
    let post = |agent: &str, id: &str, command: &str| repo.call(payload("PostToolUse", "Bash", SESSION, agent, id, command), &[]);
    let _ = pre("one", "c1", WRITER);
    let _ = pre("two", "c2", "cargo test -p x");
    repo.write("src/a.mjs", HAND);
    // The call that cannot write ends first and takes nothing from the other.
    assert_eq!(post("two", "c2", "cargo test -p x").refusal, None);
    let owner = post("one", "c1", WRITER);
    assert!(blames(&owner, "src/a.mjs"), "{owner:?}");
    assert_eq!(repo.flagged(SESSION), ["src/a.mjs"]);
}

#[test]
fn one_calls_clearing_leaves_the_flag_another_raised() {
    let repo = Repo::new("shared");
    for id in ["c1", "c2"] {
        let _ = repo.call(payload("PreToolUse", "Bash", SESSION, "", id, WRITER), &[]);
    }
    repo.write("src/a.mjs", HAND);
    assert!(blames(&repo.call(payload("PostToolUse", "Bash", SESSION, "", "c1", WRITER), &[]), "src/a.mjs"));
    // Git puts the file back: the second call clears its own flag only.
    repo.git(&["checkout", "-q", "--", "src/a.mjs"]);
    assert_eq!(repo.call(payload("PostToolUse", "Bash", SESSION, "", "c2", WRITER), &[]).refusal, None);
    assert_eq!(repo.flagged(SESSION), ["src/a.mjs"]);
}

/// A Codex rollout of the fixture's checkout; rows are stamped as they are written.
struct Rollout(String);

impl Rollout {
    fn new(repo: &Repo) -> Rollout {
        let dir = repo.scratch("codex/sessions/2026/12/14");
        std::fs::create_dir_all(&dir).expect("fixture");
        let rollout = Rollout(format!("{dir}/rollout-1.jsonl"));
        rollout.row("session_meta", serde_json::json!({ "cwd": repo.dir }));
        rollout
    }

    fn row(&self, kind: &str, body: serde_json::Value) {
        let at = iso(fixture::now_ms());
        let row = format!("{{\"timestamp\":\"{at}\",\"type\":\"{kind}\",\"payload\":{body}}}\n");
        let mut held = std::fs::read_to_string(&self.0).unwrap_or_default();
        held.push_str(&row);
        std::fs::write(&self.0, held).expect("fixture");
    }

    fn patched(&self, repo: &Repo, rel: &str, from: &str, to: &str) {
        let diff = format!("@@ -1 +1 @@\n-{from}\n+{to}\n");
        let item = serde_json::json!({ "type": "FileChange", "status": "completed",
            "changes": { repo.path(rel): { "type": "update", "unified_diff": diff, "move_path": null } } });
        self.row("event_msg", serde_json::json!({ "type": "item_completed", "item": item }));
    }
}

/// The time as a rollout row writes it.
fn iso(ms: i64) -> String {
    let call = hook_core::testing::TestCall::new(serde_json::json!({ "hook_event_name": "Stop" })).now_ms(ms).build();
    call.iso_now()
}

#[test]
fn a_codex_patch_silences_the_block_and_leaves_the_file_held() {
    let repo = Repo::new("codex");
    let rollout = Rollout::new(&repo);
    let answer = repo.run(SESSION, WRITER, || {
        repo.write("src/a.mjs", HAND);
        rollout.patched(&repo, "src/a.mjs", "export const a = 1;", "export const a = 9;");
    });
    assert_eq!(answer.refusal, None, "{answer:?}");
    assert_eq!(repo.flagged(SESSION), ["src/a.mjs"]);
}

#[test]
fn a_hand_write_beside_a_codex_patch_is_blamed_and_an_open_call_is_named() {
    let repo = Repo::new("codexbeside");
    let rollout = Rollout::new(&repo);
    let answer = repo.run(SESSION, WRITER, || {
        repo.write("src/a.mjs", HAND);
        rollout.patched(&repo, "src/a.mjs", "export const a = 1;", "export const a = 9;");
        repo.write("src/b.mjs", "export const b = 9;\n");
        rollout.row("response_item", serde_json::json!({ "type": "custom_tool_call", "call_id": "c1" }));
    });
    let text = answer.refusal.clone().unwrap_or_default();
    assert!(blames(&answer, "src/b.mjs") && !blames(&answer, "src/a.mjs"), "{answer:?}");
    assert!(text.contains("A Codex session is writing in this checkout") && text.contains("commit your own paths by name"), "{text}");
}
