//! The port and hooks/landed-notice.mjs on a repo with a commit that is not pushed, and what a prompt costs when there
//! is nothing to push.

use hook_core::testing::{TempDir, TestCall};
use hook_core::Budget;
use hook_landed_notice::CHECK;
use hook_parity::{kit_root, Pair, Side};
use kit_base::Env;
use serde_json::json;

const CONFIG: &str = "ids:\n  key: \"KIT\"\n";

fn commit(side: &Side, file: &str, subject: &str) {
    side.write(&format!("repo/{file}"), "x\n");
    side.git(&["add", "-A"]);
    side.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", subject]);
}

#[test]
fn the_port_answers_as_the_hook_does() {
    let pair = Pair::new(|side| {
        side.write("repo/.ai/config.yml", CONFIG);
        commit(side, "a.rs", "first (implements KIT-T1)");
        side.git(&["remote", "add", "origin", "."]);
        side.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        commit(side, "b.rs", "second (implements KIT-T2)");
    });
    let report = pair.compare(CHECK, |side| json!({ "hook_event_name": "UserPromptSubmit", "session_id": "parity", "cwd": side.repo, "prompt": "what landed?" }));
    // The two fixtures' commits differ only in their time, so in their shas.
    let without_shas = |out: &str| {
        out.lines().map(|line| line.split(' ').filter(|word| !(word.len() == 8 && word.bytes().all(|b| b.is_ascii_hexdigit()))).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>()
    };
    assert!(report.javascript.stdout.contains("second (implements KIT-T2)"), "the case meant to speak does: {:?}", report.javascript);
    assert_eq!(without_shas(&report.rust.stdout), without_shas(&report.javascript.stdout));
    assert_eq!(report.rust.status, report.javascript.status);
}

#[test]
fn a_prompt_in_a_pushed_repo_starts_no_program() {
    let dir = TempDir::new("landed");
    dir.write("repo/.ai/config.yml", CONFIG);
    let repo = dir.path("repo");
    let machine = Env::from_process();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["add", "-A"],
        &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "one"],
        &["remote", "add", "origin", "."],
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    ] {
        let done = kit_base::exec::git_try(args, &repo, &machine);
        assert!(done.ok, "{args:?}: {}", done.out);
    }
    let event = json!({ "hook_event_name": "UserPromptSubmit", "session_id": "s1", "prompt": "hello" });
    let call = TestCall::new(event).cwd(&repo).kit_root(&kit_root()).env("CLAUDE_KIT_TURN_STATE", &dir.path("state"));
    call.assert_within(CHECK, Budget { starts: 0, ..CHECK.budget() }).expect("the check runs");
}
