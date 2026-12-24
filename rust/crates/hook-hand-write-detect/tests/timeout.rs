//! The check ended at its limit (hooks/hand-write-timeout.test.mjs), and the failures that refuse.

mod fixture;

use fixture::{payload, Repo, SESSION};
use hook_core::testing::TestCall;
use hook_core::Answer;
use hook_hand_write_detect::CHECK;
use kit_store::frameworks::hand_writes::snapshot_slot;

const WRITER: &str = "node scratch.js";

fn ended(repo: &Repo, event: &str, session: &str, command: &str) -> Answer {
    let mut call = TestCall::new(payload(event, "Bash", session, "", "slow", command)).cwd(&repo.dir);
    for name in ["PATH", "SystemRoot"] {
        if let Ok(value) = std::env::var(name) {
            call = call.env(name, &value);
        }
    }
    CHECK.at_limit(&call.env("CLAUDE_KIT_TURN_STATE", &repo.scratch("state")).build())
}

fn said(answer: &Answer) -> &str {
    answer.refusal.as_deref().unwrap_or("")
}

#[test]
fn a_call_that_can_write_is_refused_before_it_runs_and_a_reader_is_not() {
    let repo = Repo::new("limitpre");
    assert!(said(&ended(&repo, "PreToolUse", SESSION, WRITER)).contains("did not run"));
    for line in ["ls -la", "git ls-files hooks | xargs sha256sum | head -3", "git ls-files hooks | xargs -n 1 -I{} sha256sum {} | head -3", "find . -name \"*.rs\" | xargs wc -l 2>&1"] {
        assert_eq!(ended(&repo, "PreToolUse", SESSION, line).refusal, None, "{line}");
    }
    for line in [
        "find . -name \"*.tmp\" -delete",
        "find . -name \"*.rs\" -exec sed -i s/a/b/ {} +",
        "git ls-files | xargs rm",
        "git ls-files | xargs sh -c \"echo x\"",
        "git ls-files | xargs sha256sum > src/sums.txt",
        "node scripts/mutate.mjs | head -3",
    ] {
        assert!(ended(&repo, "PreToolUse", SESSION, line).refusal.is_some(), "{line}");
    }
    assert!(said(&ended(&repo, "PreToolUse", "", WRITER)).contains("Nothing about the call was read"));
}

#[test]
fn only_listed_options_give_a_read_only_verdict() {
    let repo = Repo::new("limitflags");
    for line in ["git ls-files | xargs -0 -n1 wc -l", "git ls-files | xargs -r -I{} sha256sum {}", "find . -mtime -1 -name \"*.rs\" -print0 | xargs -0 wc -l"] {
        assert_eq!(ended(&repo, "PreToolUse", SESSION, line).refusal, None, "{line}");
    }
    for line in [
        "git ls-files | xargs -i rm x",
        "git ls-files | xargs -l rm",
        "git ls-files | xargs -e rm",
        "git ls-files | xargs -0r wc -l",
        "git ls-files | xargs --max-args=1 wc -l",
        "find . -fprint0 src/a.mjs",
        "find . -newoption",
        "./find . -name x",
        "git ls-files | ./xargs wc -l",
    ] {
        assert!(ended(&repo, "PreToolUse", SESSION, line).refusal.is_some(), "{line}");
    }
}

#[test]
fn a_folder_the_check_does_not_judge_still_runs() {
    let repo = Repo::bare("limitbare");
    assert_eq!(ended(&repo, "PreToolUse", SESSION, WRITER).refusal, None);
}

#[test]
fn after_the_call_an_unfinished_snapshot_is_refused_and_ledgered_as_unjudged() {
    let repo = Repo::new("limitpost");
    assert_eq!(repo.call(payload("PreToolUse", "Bash", SESSION, "", "slow", WRITER), &[]).refusal, None);
    repo.write("src/a.mjs", "export const a = 9;\n");
    assert!(said(&ended(&repo, "PostToolUse", SESSION, WRITER)).contains("The call ran."));
    let records = repo.turns().read_records(&repo.root, &format!("handwrites-{SESSION}"));
    assert!(records.iter().any(|row| row["op"] == "unjudged"), "{records:?}");
    assert!(repo.turns().read(&repo.root, &snapshot_slot(SESSION, "slow")).is_some());
}

#[test]
fn a_snapshot_that_cannot_be_read_refuses() {
    let repo = Repo::new("unreadable");
    assert_eq!(repo.call(payload("PreToolUse", "Bash", SESSION, "", "t", WRITER), &[]).refusal, None);
    let slot = snapshot_slot(SESSION, "t");
    let turns = repo.turns();
    let file = std::fs::read_dir(&turns.dir).expect("state").flatten().find(|entry| entry.file_name().to_string_lossy().contains(&slot)).expect("snapshot");
    std::fs::write(file.path(), "not json").expect("fixture");
    let answer = repo.call(payload("PostToolUse", "Bash", SESSION, "", "t", WRITER), &[]);
    assert!(said(&answer).contains("its snapshot cannot be read"), "{answer:?}");
}
