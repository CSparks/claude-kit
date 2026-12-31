//! A shell call beside another writer's Edit of a file: whose change it is (KIT-T2689).

use std::path::Path;

use hook_hand_write_detect::edits::drop_landed_edits;
use hook_hand_write_detect::CHECK;
use kit_store::frameworks::hand_writes::hand_writes;
use kit_store::tool_writes::record_predicted_write;
use serde_json::json;
use tree_changes::testing::Repo;

const FILE: &str = "src/a.mjs";
const ANNOUNCED: &str = "export const a = 7;\n";
const NEW: &str = "export const a = 9;\n";
const READER: &str = "q code x; builds | tail -8; node list.js";
/// Another agent of the session that makes the call.
const PLANTER: &str = "S1|planter";

/// What the check before `writer`'s Write leaves in the ledger.
fn announce(repo: &Repo, writer: &str, rel: &str) {
    let call = repo.event("PreToolUse", "S1", "edit", "");
    let file = repo.dir.path(&format!("repo/{rel}"));
    record_predicted_write(&tree_changes::turns_of(&call), &repo.root(), rel, Path::new(&file), &json!({ "content": ANNOUNCED }), writer, call.clock.now_ms, &call.env);
}

fn told(repo: &Repo, command: &str, action: impl FnOnce()) -> String {
    repo.call(CHECK, command, action).0.refusal.unwrap_or_default()
}

fn held(repo: &Repo) -> Vec<String> {
    hand_writes(&tree_changes::turns_of(&repo.event("PostToolUse", "S1", "x", "")), &repo.root(), "S1")
}

#[test]
fn an_edit_of_another_agent_that_is_landing_is_not_the_calls() {
    for writer in [PLANTER, "S2|"] {
        let repo = Repo::new();
        let text = told(&repo, READER, || {
            announce(&repo, writer, FILE);
            // Not the announced text: only the announcement says who saves.
            repo.write(FILE, NEW);
        });
        assert_eq!(text, "", "{writer}");
        assert!(held(&repo).is_empty(), "{writer}");
    }
}

#[test]
fn a_shell_write_is_still_named_beside_other_writers() {
    let own = Repo::new();
    let text = told(&own, READER, || {
        announce(&own, "S1|", FILE);
        own.write(FILE, NEW);
    });
    assert!(text.contains(FILE), "the caller's own announcement excuses nothing");

    let named = Repo::new();
    let text = told(&named, "sed -i s/1/9/ src/a.mjs", || {
        announce(&named, PLANTER, FILE);
        named.write(FILE, NEW);
    });
    assert!(text.contains(FILE), "the command names the file");

    let ended = Repo::new();
    let text = told(&ended, READER, || {
        announce(&ended, "OTHER|", FILE);
        ended.write(FILE, ANNOUNCED);
        ended.record_edit(FILE);
        ended.write(FILE, NEW);
    });
    assert!(text.contains(FILE), "their edit had ended when the file changed again");

    let earlier = Repo::new();
    announce(&earlier, PLANTER, FILE);
    std::thread::sleep(std::time::Duration::from_millis(60));
    assert!(told(&earlier, READER, || earlier.write(FILE, NEW)).contains(FILE), "announced before the call");

    let beside = Repo::new();
    let text = told(&beside, READER, || {
        announce(&beside, PLANTER, FILE);
        beside.write(FILE, ANNOUNCED);
        beside.write("src/b.mjs", NEW);
    });
    assert!(text.contains("src/b.mjs") && !text.contains(FILE), "{text}");
    assert_eq!(held(&beside), ["src/b.mjs"]);
}

/// The first look read the ledger before the edit announced its text.
#[test]
fn the_second_look_finds_an_edit_announced_after_the_first() {
    let repo = Repo::new();
    let call = repo.event("PostToolUse", "S1", "x", READER);
    let left = |repo: &Repo| {
        let mut files = vec![FILE.to_string()];
        drop_landed_edits(&repo.root(), &mut files, call.clock.now_ms, &call);
        files
    };
    repo.write(FILE, ANNOUNCED);
    assert_eq!(left(&repo), [FILE]);
    announce(&repo, PLANTER, FILE);
    repo.record_edit(FILE);
    assert!(left(&repo).is_empty());
    repo.write(FILE, NEW);
    let mut other = vec![FILE.to_string()];
    let theirs = repo.event("PostToolUse", "S1", "x", "sed -i s/7/9/ src/a.mjs");
    drop_landed_edits(&repo.root(), &mut other, theirs.clock.now_ms, &theirs);
    assert_eq!(other, [FILE], "a text no edit left");
}
