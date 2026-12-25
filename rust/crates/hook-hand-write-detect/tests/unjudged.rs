//! A shell call whose comparison ran out of time or failed, at the commit that follows. Commands are text only.

use hook_hand_write_detect::CHECK;
use kit_store::frameworks::hand_writes::hand_writes;
use tree_changes::testing::Repo;

const COMMAND: &str = "node scratch.js";
const NEW: &str = "export const a = 9;\n";

fn commit(repo: &Repo) -> String {
    let call = repo.event("PreToolUse", "S1", "commit", "git add -- src && git commit -m \"change KIT-T1\"");
    hook_commit_gate::CHECK.run(&call).expect("the gate runs").refusal.unwrap_or_default()
}

fn holds(repo: &Repo) -> bool {
    commit(repo).contains("src/a.mjs")
}

/// The agent's own save, so that only the hold on an unjudged call can refuse the file.
fn credited(repo: &Repo) {
    let call = repo.event("PostToolUse", "S1", "x", "");
    kit_store::frameworks::turn_writes::record_session_path(&tree_changes::turns_of(&call), &repo.root(), "src/a.mjs", "S1", &call.env);
}

#[test]
fn a_call_out_of_time_is_held_at_the_commit_until_its_comparison_is_done() {
    let repo = Repo::new();
    let started = repo.start(CHECK, "S1", COMMAND);
    repo.write("src/a.mjs", NEW);
    credited(&repo);
    assert!(!holds(&repo), "nothing else refuses the file");
    let text = CHECK.at_limit(&started.event("PostToolUse")).context.unwrap_or_default();
    assert!(text.contains("a commit is refused"), "{text}");
    assert!(holds(&repo));
    // The run that was left behind ends: from here the file has a flag of its own.
    assert!(started.end(CHECK).0.refusal.is_some_and(|text| text.contains("src/a.mjs")));
    let turns = tree_changes::turns_of(&repo.event("PostToolUse", "S1", "x", ""));
    assert_eq!(hand_writes(&turns, &repo.root(), "S1"), ["src/a.mjs"]);
    assert!(turns.read_slots(&repo.root(), "hwsnap-").is_empty());
}

/// The service that saw the call begin has ended: this process never heard of it.
#[test]
fn a_call_that_outlived_its_service_is_held_at_the_commit() {
    let repo = Repo::new();
    repo.write("src/a.mjs", NEW);
    credited(&repo);
    let after = |command| CHECK.run(&repo.event("PostToolUse", "S1", command, command)).unwrap().context.unwrap_or_default();
    assert_eq!(after("cat src/a.mjs"), "", "it only read");
    assert!(!holds(&repo));
    let told = after(COMMAND);
    assert!(told.contains("changed is not known") && told.contains("no service answers"), "{told}");
    assert!(holds(&repo));
    assert!(hook_shell_writes_credits_nothing(&repo));
}

/// Another hook of the same event compares nothing either.
fn hook_shell_writes_credits_nothing(repo: &Repo) -> bool {
    tree_changes::after(&repo.event("PostToolUse", "S1", COMMAND, COMMAND)).unwrap().is_none()
}

#[test]
fn a_comparison_that_ends_before_the_limit_is_settled_or_finds_nothing_leaves_no_hold() {
    let repo = Repo::new();
    let started = repo.start(CHECK, "S1", COMMAND);
    started.end(CHECK);
    CHECK.at_limit(&started.event("PostToolUse"));
    repo.write("src/a.mjs", NEW);
    credited(&repo);
    assert!(!holds(&repo));
}

#[test]
fn a_call_git_could_not_answer_for_is_held_and_the_fault_is_told() {
    let repo = Repo::new();
    let started = repo.start(CHECK, "S1", COMMAND);
    let index = repo.dir.path("repo/.git/index");
    let whole = std::fs::read(&index).unwrap();
    repo.write("src/a.mjs", NEW);
    credited(&repo);
    std::fs::write(&index, "damaged").unwrap();
    assert!(CHECK.run(&started.event("PostToolUse")).is_err());
    std::fs::write(&index, whole).unwrap();
    assert!(holds(&repo));
}

#[test]
fn a_listing_that_ended_after_the_call_began_is_not_what_stood_before() {
    let repo = Repo::new();
    std::thread::sleep(std::time::Duration::from_millis(60));
    let call = |event| repo.event(event, "S1", "late", COMMAND);
    let first = call("PreToolUse");
    // The call is noted, its limit passes, and the listing is taken from a tree the call already wrote to.
    CHECK.run(&first).unwrap();
    CHECK.at_limit(&first);
    repo.write("src/a.mjs", NEW);
    assert!(CHECK.run(&call("PostToolUse")).unwrap().refusal.is_some_and(|text| text.contains("src/a.mjs")));
}
