use std::cell::RefCell;
use std::fs;

use serde_json::{json, Value};

use super::pending::{blob_id, pending_hand_writes, ShellTree};
use super::*;
use crate::frameworks::tests::scratch;
use crate::turn_state::TurnStore;

/// A shell tree whose comparison answers what the snapshot lists under `changed`; `failed` snapshots cannot be compared.
#[derive(Default)]
struct Tree {
    asked: RefCell<usize>,
    /// What is staged for every path: its working file when None.
    staged: Option<Option<String>>,
    /// HEAD's blob of every path.
    head: Option<String>,
    unreadable_index: bool,
}

impl ShellTree for Tree {
    type Now = ();
    fn content_hash(&self, _: &str, _: &str) -> String {
        String::new()
    }
    fn is_source(&self, path: &str) -> bool {
        path.ends_with(".mjs")
    }
    fn now(&self, _: &str) -> Option<()> {
        *self.asked.borrow_mut() += 1;
        Some(())
    }
    fn hand_written(&self, _: &str, state: &Value, _: Option<&()>) -> Result<Vec<String>, String> {
        let changed = state.get("changed").and_then(Value::as_array).ok_or("no tree")?;
        Ok(changed.iter().filter_map(Value::as_str).map(str::to_string).collect())
    }
    fn staged(&self, root: &str, rel: &str) -> Result<Option<String>, String> {
        if self.unreadable_index {
            return Err("the index is damaged".to_string());
        }
        Ok(match &self.staged {
            Some(staged) => staged.clone(),
            None => fs::read(format!("{root}/{rel}")).ok().map(|bytes| blob_id(&bytes)),
        })
    }
    fn committed(&self, _: &str, _: &str) -> Result<Option<String>, String> {
        Ok(self.head.clone())
    }
    fn changed_paths(&self, root: &str) -> Result<Vec<String>, String> {
        let mut paths: Vec<String> = fs::read_dir(format!("{root}/src")).unwrap().map(|e| format!("src/{}", e.unwrap().file_name().to_string_lossy())).collect();
        paths.sort();
        Ok(paths)
    }
    fn unmoved(&self, _: &str, paths: Vec<String>) -> Vec<String> {
        paths
    }
}

/// An index that holds `content` for every path.
fn holding(content: &[u8]) -> Tree {
    Tree { staged: Some(Some(blob_id(content))), ..Tree::default() }
}

fn nothing_staged() -> Tree {
    Tree { staged: Some(None), ..Tree::default() }
}

fn setup(name: &str) -> (TurnStore, String) {
    let root = scratch(name);
    fs::create_dir_all(format!("{root}/src")).unwrap();
    fs::write(format!("{root}/src/a.mjs"), "a").unwrap();
    (TurnStore { dir: format!("{root}/state"), uid: None, dry_run: false }, root)
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

const A: &str = "src/a.mjs";

fn pend(turns: &TurnStore, root: &str, session: &str, tree: &Tree, now: i64) -> Vec<String> {
    pending_hand_writes(turns, root, session, tree, now).expect("the tree answers")
}

/// What an Edit of `content` leaves in the ledger, confirmed at `ts`.
fn judged(turns: &TurnStore, root: &str, content: &[u8], ts: i64) {
    let edit = json!({ "p": A, "h": crate::tool_writes::hash_of(content), "ts": ts, "w": "S1", "c": true });
    crate::tickets::tool_write_ledger::append_tool_write_entries(turns, root, &[edit]);
}

#[test]
fn no_flag_is_evicted_and_a_call_withdraws_only_its_own() {
    let (turns, root) = setup("ledger");
    let refused = |sid: &str| !pend(&turns, &root, sid, &Tree::default(), 0).is_empty();
    add_hand_writes(&turns, &root, "S1", &names(&[A]), 1, "call-A");
    let flood: Vec<String> = (0..1200).map(|i| format!("gen/{i}.mjs")).collect();
    add_hand_writes(&turns, &root, "S1", &flood, 1, "call-B");
    assert!(refused("S1"));
    assert_eq!(hand_writes(&turns, &root, "S1").len(), 1201);
    withdraw_hand_writes(&turns, &root, "S1", &flood, "call-B");
    assert!(hand_writes(&turns, &root, "S1") == [A] && refused("S1"));

    add_hand_writes(&turns, &root, "S2", &names(&[A]), 1, "call-A");
    add_hand_writes(&turns, &root, "S2", &names(&[A]), 1, "call-B");
    withdraw_hand_writes(&turns, &root, "S2", &names(&[A]), "call-B");
    assert!(refused("S2"));
    withdraw_hand_writes(&turns, &root, "S2", &names(&[A]), "call-A");
    assert!(!refused("S2"));

    add_hand_writes(&turns, &root, "S3", &names(&[A]), 1, "call-A");
    note_codex_accounted(&turns, &root, "S3", &names(&[A]), "call-A");
    assert_eq!(hold_kinds(&turns, &root, "S3", &names(&[A, "b"])), [(A.to_string(), "codex"), ("b".to_string(), "unjudged")]);
    clear_hand_write(&turns, &root, "S3", A);
    assert!(!refused("S3"));

    turns.write(&root, &json!({ "files": [A], "at": {} }), "handwrites-S4");
    assert!(refused("S4"));
    clear_hand_write(&turns, &root, "S4", A);
    assert!(!refused("S4"));
    assert_eq!(hold_remedy(false).len(), 1);
    assert!(is_post_event(&json!({ "tool_response": {} })) && !is_post_event(&json!({ "hook_event_name": "PreToolUse" })));
}

#[test]
fn a_call_that_cannot_be_compared_finds_nothing_in_a_file_left_as_a_tool_wrote_it() {
    let (turns, root) = setup("uncomparable");
    let now = 100_000_000;
    // An edit from long before the call, its file saved again since with the same content.
    judged(&turns, &root, b"a", 1);
    turns.write(&root, &json!({ "canWrite": true, "ts": 50, "failed": true }), &snapshot_slot("S1", "c1"));
    let held = || pend(&turns, &root, "S1", &Tree::default(), now);
    assert!(held().is_empty(), "{:?}", held());
    fs::write(format!("{root}/src/a.mjs"), "by a shell").unwrap();
    assert_eq!(held(), [A]);
}

fn wall_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

#[test]
fn files_older_than_a_call_that_cannot_be_compared_are_not_its_findings() {
    let (turns, root) = setup("older");
    // Untracked, written by nobody this session knows, staged as they stand and there before the call began.
    let weapons: Vec<String> = (0..15).map(|at| format!("src/gun{at:02}.mjs")).collect();
    for gun in &weapons {
        fs::write(format!("{root}/{gun}"), "a").unwrap();
    }
    fs::remove_file(format!("{root}/{A}")).unwrap();
    let now = wall_ms();
    turns.write(&root, &json!({ "canWrite": true, "ts": now + 60_000, "failed": true }), &snapshot_slot("S1", "c1"));
    let held = || pend(&turns, &root, "S1", &Tree::default(), now + 120_000);
    assert!(held().is_empty(), "{:?}", held());
    turns.write(&root, &json!({ "canWrite": true, "ts": now - 60_000, "failed": true }), &snapshot_slot("S1", "c2"));
    assert_eq!(held(), weapons, "written during a call, by no tool");
}

#[test]
fn a_file_written_during_the_call_and_dated_back_stays_held() {
    let (turns, root) = setup("backdated");
    let now = wall_ms();
    turns.write(&root, &json!({ "canWrite": true, "ts": now - 60_000, "failed": true }), &snapshot_slot("S1", "c1"));
    fs::write(format!("{root}/{A}"), "by a shell").unwrap();
    let day_before = std::time::SystemTime::now() - std::time::Duration::from_secs(86_400);
    fs::File::options().write(true).open(format!("{root}/{A}")).unwrap().set_modified(day_before).unwrap();
    assert_eq!(pend(&turns, &root, "S1", &Tree::default(), now), [A]);
}

#[test]
fn other_bytes_staged_than_the_working_file_keeps_the_path_held() {
    let (turns, root) = setup("staged");
    let now = wall_ms();
    // The working file is as a tool left it; the index still carries what a shell put there.
    judged(&turns, &root, b"a", now + 90_000);
    turns.write(&root, &json!({ "canWrite": true, "ts": now + 60_000, "failed": true }), &snapshot_slot("S1", "c1"));
    let held = |tree: Tree| pend(&turns, &root, "S1", &tree, now + 120_000);
    assert_eq!(held(holding(b"by a shell")), [A]);
    assert!(held(holding(b"a")).is_empty());
    // HEAD's own content staged is nobody's new staging.
    let untouched = Tree { head: Some(blob_id(b"older")), ..holding(b"older") };
    assert!(held(untouched).is_empty());
}

#[test]
fn a_path_with_no_mark_is_untouched_by_what_is_staged() {
    let (turns, root) = setup("unmarked");
    for tree in [holding(b"anything else"), nothing_staged(), Tree { unreadable_index: true, ..Tree::default() }] {
        assert!(pend(&turns, &root, "S1", &tree, wall_ms()).is_empty());
    }
}

#[test]
fn a_flagged_path_is_released_only_with_the_judged_bytes_staged_and_in_the_file() {
    let (turns, root) = setup("flagged-staged");
    add_hand_writes(&turns, &root, "S1", &names(&[A]), 1, "call-A");
    judged(&turns, &root, b"a", wall_ms() + 90_000);
    let held = |tree: Tree| pend(&turns, &root, "S1", &tree, wall_ms());
    assert_eq!(held(holding(b"by a shell")), [A]);
    assert_eq!(held(nothing_staged()), [A]);
    // HEAD's content staged under another working file is still not the judged write.
    assert_eq!(held(Tree { head: Some(blob_id(b"older")), ..holding(b"older") }), [A]);
    assert!(held(holding(b"a")).is_empty());
    fs::write(format!("{root}/{A}"), "by a shell").unwrap();
    assert_eq!(held(holding(b"a")), [A]);
    let broken = Tree { unreadable_index: true, ..Tree::default() };
    assert!(pending_hand_writes(&turns, &root, "S1", &broken, wall_ms()).is_err());
}

#[test]
fn a_staged_blob_with_no_working_file_is_judged_and_a_deletion_is_not() {
    let (turns, root) = setup("gone");
    add_hand_writes(&turns, &root, "S1", &names(&[A]), 1, "call-A");
    fs::remove_file(format!("{root}/{A}")).unwrap();
    let held = |tree: Tree| pend(&turns, &root, "S1", &tree, wall_ms());
    assert_eq!(held(holding(b"by a shell")), [A]);
    assert!(held(nothing_staged()).is_empty());
}

/// A long-lived checkout: hundreds of marked paths over a ledger of tens of thousands of tool writes.
#[test]
fn many_marked_paths_are_judged_from_one_reading_of_a_long_ledger() {
    const MARKED: usize = 300;
    const OTHER_WRITES: usize = 60_000;
    let (turns, root) = setup("long-ledger");
    let marked: Vec<String> = (0..MARKED).map(|at| format!("src/m{at}.mjs")).collect();
    add_hand_writes(&turns, &root, "S1", &marked, 1, "call-A");
    let write = |path: &str, confirmed: bool| json!({ "p": path, "h": crate::tool_writes::hash_of(b"a"), "ts": 2, "w": "S1", "c": confirmed });
    let mut ledger: Vec<Value> = (0..OTHER_WRITES).map(|at| write(&format!("gen/{at}.mjs"), true)).collect();
    for path in &marked {
        fs::write(format!("{root}/{path}"), "a").unwrap();
        ledger.extend([write(path, false), write(path, true)]);
    }
    let lines: String = ledger.iter().map(|entry| format!("{entry}\n")).collect();
    fs::create_dir_all(&turns.dir).unwrap();
    fs::write(turns.records_path(true, &root, "toolwrites").expect("a ledger"), lines).unwrap();
    let started = std::time::Instant::now();
    assert!(pend(&turns, &root, "S1", &Tree::default(), 10).is_empty());
    assert!(started.elapsed() < std::time::Duration::from_secs(8), "{:?}", started.elapsed());
}

#[test]
fn an_unjudged_call_is_settled_once_and_an_uncomparable_one_stays() {
    let (turns, root) = setup("settle");
    let now = 100_000_000;
    let held = |sid: &str| pend(&turns, &root, sid, &Tree::default(), now);
    turns.write(&root, &json!({ "canWrite": true, "ts": 1, "changed": [A] }), &snapshot_slot("S1", "c1"));
    assert_eq!(held("S1"), [A]);
    assert!(turns.read(&root, &snapshot_slot("S1", "c1")).is_none());
    assert_eq!(hand_writes(&turns, &root, "S1"), [A]);

    turns.write(&root, &json!({ "canWrite": true, "ts": 1, "failed": true }), &snapshot_slot("S2", "c1"));
    assert_eq!(held("S2"), [A]);
    assert!(turns.read(&root, &snapshot_slot("S2", "c1")).is_some());

    turns.write(&root, &json!({ "ts": 1, "changed": [A] }), &snapshot_slot("S3", "reader"));
    assert!(held("S3").is_empty() && turns.read(&root, &snapshot_slot("S3", "reader")).is_none());

    turns.write(&root, &json!({ "canWrite": true, "ts": now, "changed": [A] }), &snapshot_slot("S4", "young"));
    assert_eq!(held("S4"), [A]);
    assert!(hand_writes(&turns, &root, "S4").is_empty());
    note_refused(&turns, &root, "S4", &snapshot_slot("S4", "young"));
    assert!(held("S4").is_empty());
}
