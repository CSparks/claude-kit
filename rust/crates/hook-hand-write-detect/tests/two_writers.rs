//! A shell call beside another writer's Edit of a file: whose change it is (KIT-T2689, KIT-T2691).

use std::path::Path;
use std::time::{Duration, SystemTime};

use hook_hand_write_detect::landed::take_landed_edits;
use hook_hand_write_detect::CHECK;
use kit_store::frameworks::hand_writes::hand_writes;
use kit_store::frameworks::turn_writes::record_session_path;
use kit_store::tool_writes::{hash_of, record_predicted_write, record_tool_write};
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

/// What the recorder after `writer`'s Write leaves for a file that holds `text`.
fn confirm(repo: &Repo, writer: &str, rel: &str, text: &str) {
    let call = repo.event("PostToolUse", "S1", "edit", "");
    record_tool_write(&tree_changes::turns_of(&call), &repo.root(), rel, &hash_of(text.as_bytes()), call.clock.now_ms, writer, false);
}

fn told(repo: &Repo, command: &str, action: impl FnOnce()) -> String {
    repo.call(CHECK, command, action).0.refusal.unwrap_or_default()
}

fn held(repo: &Repo) -> Vec<String> {
    hand_writes(&tree_changes::turns_of(&repo.event("PostToolUse", "S1", "x", "")), &repo.root(), "S1")
}

/// Whether the commit gate refuses the file as it stands now.
fn is_refused_at_the_commit(repo: &Repo) -> bool {
    let call = repo.event("PreToolUse", "S1", "commit", "git commit -m \"change KIT-T1\"");
    // The session's own path, so that only the hold can refuse it.
    record_session_path(&tree_changes::turns_of(&call), &repo.root(), FILE, "S1", &call.env);
    repo.git(&["add", FILE]);
    hook_commit_gate::CHECK.run(&call).expect("the gate runs").refusal.unwrap_or_default().contains(FILE)
}

#[test]
fn an_edit_that_is_landing_is_not_the_calls_and_is_held_until_it_is_confirmed() {
    for writer in [PLANTER, "S2|"] {
        let repo = Repo::new();
        let text = told(&repo, READER, || {
            announce(&repo, writer, FILE);
            // Not the announced text: only the announcement says who saves.
            repo.write(FILE, NEW);
        });
        assert_eq!(text, "", "{writer}");
        assert_eq!(held(&repo), [FILE], "{writer}");
        assert!(is_refused_at_the_commit(&repo), "{writer}: no confirmed edit left this text");
        confirm(&repo, writer, FILE, ANNOUNCED);
        assert!(is_refused_at_the_commit(&repo), "{writer}: the confirmed text is another one");
        repo.write(FILE, ANNOUNCED);
        assert!(!is_refused_at_the_commit(&repo), "{writer}: the file holds the confirmed text");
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
    std::thread::sleep(Duration::from_millis(60));
    assert!(told(&earlier, READER, || earlier.write(FILE, NEW)).contains(FILE), "announced before the call");

    let ahead = Repo::new();
    let text = told(&ahead, READER, || {
        announce(&ahead, PLANTER, FILE);
        ahead.write(FILE, NEW);
        let file = std::fs::File::options().write(true).open(ahead.dir.path(&format!("repo/{FILE}"))).expect("the file is there");
        file.set_modified(SystemTime::now() + Duration::from_secs(3600)).expect("the date is set");
    });
    assert!(text.contains(FILE), "a date in the future is no fresh save");

    let beside = Repo::new();
    let text = told(&beside, READER, || {
        announce(&beside, PLANTER, FILE);
        beside.write(FILE, ANNOUNCED);
        beside.write("src/b.mjs", NEW);
    });
    assert!(text.contains("src/b.mjs") && !text.contains(FILE), "{text}");
    assert_eq!(held(&beside), ["src/b.mjs"]);
}

/// The files still named, and the ones held without blame.
fn look(repo: &Repo, command: &str) -> (Vec<String>, Vec<String>) {
    let call = repo.event("PostToolUse", "S1", "x", command);
    let mut files = vec![FILE.to_string()];
    let open = take_landed_edits(&repo.root(), &mut files, call.clock.now_ms, &call);
    (files, open)
}

/// The first look read the ledger before the edit announced its text.
#[test]
fn the_second_look_finds_an_edit_announced_after_the_first() {
    let repo = Repo::new();
    let (file, none) = (vec![FILE.to_string()], Vec::new());
    repo.write(FILE, ANNOUNCED);
    assert_eq!(look(&repo, READER), (file.clone(), none.clone()));
    announce(&repo, PLANTER, FILE);
    assert_eq!(look(&repo, READER), (none.clone(), file.clone()), "announced and not confirmed");
    confirm(&repo, PLANTER, FILE, ANNOUNCED);
    assert_eq!(look(&repo, READER), (none.clone(), none.clone()));
    repo.write(FILE, NEW);
    assert_eq!(look(&repo, "sed -i s/7/9/ src/a.mjs"), (file, none), "a text no edit left");
}
