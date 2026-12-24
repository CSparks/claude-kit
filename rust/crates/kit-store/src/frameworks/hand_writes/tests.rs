use std::cell::RefCell;
use std::fs;

use serde_json::{json, Value};

use super::pending::{pending_hand_writes, ShellTree};
use super::*;
use crate::frameworks::tests::scratch;
use crate::turn_state::TurnStore;

/// A shell tree whose comparison answers what the snapshot lists under `changed`; `failed` snapshots cannot be compared.
#[derive(Default)]
struct Tree {
    asked: RefCell<usize>,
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
    fn unmoved(&self, _: &str, paths: Vec<String>) -> Vec<String> {
        paths
    }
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

#[test]
fn no_flag_is_evicted_and_a_call_withdraws_only_its_own() {
    let (turns, root) = setup("ledger");
    let refused = |sid: &str| !pending_hand_writes(&turns, &root, sid, &names(&[A]), &Tree::default(), 0).is_empty();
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
fn an_unjudged_call_is_settled_once_and_an_uncomparable_one_stays() {
    let (turns, root) = setup("settle");
    let now = 100_000_000;
    let pend = |sid: &str| pending_hand_writes(&turns, &root, sid, &names(&[A]), &Tree::default(), now);
    turns.write(&root, &json!({ "canWrite": true, "ts": 1, "changed": [A] }), &snapshot_slot("S1", "c1"));
    assert_eq!(pend("S1"), [A]);
    assert!(turns.read(&root, &snapshot_slot("S1", "c1")).is_none());
    assert_eq!(hand_writes(&turns, &root, "S1"), [A]);

    turns.write(&root, &json!({ "canWrite": true, "ts": 1, "failed": true }), &snapshot_slot("S2", "c1"));
    assert_eq!(pend("S2"), [A]);
    assert!(turns.read(&root, &snapshot_slot("S2", "c1")).is_some());

    turns.write(&root, &json!({ "ts": 1, "changed": [A] }), &snapshot_slot("S3", "reader"));
    assert!(pend("S3").is_empty() && turns.read(&root, &snapshot_slot("S3", "reader")).is_none());

    turns.write(&root, &json!({ "canWrite": true, "ts": now, "changed": [A] }), &snapshot_slot("S4", "young"));
    assert_eq!(pend("S4"), [A]);
    assert!(hand_writes(&turns, &root, "S4").is_empty());
    note_refused(&turns, &root, "S4", &snapshot_slot("S4", "young"));
    assert!(pend("S4").is_empty());
}
