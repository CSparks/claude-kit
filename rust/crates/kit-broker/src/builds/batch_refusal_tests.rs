//! The marker's rules (hooks/write-batch.test.mjs drives them through the write guard), and each side reading the
//! other's markers in one fixture slot folder.

use std::path::Path;
use std::process::Command;

use kit_base::Env;
use serde_json::{json, Value};

use super::*;
use crate::scratch::Scratch;

const NOW: i64 = 1_700_000_000_000;
const WRITER: &str = "S1|agentA";

fn slot_env(folder: &str) -> Env {
    Env::from_pairs([("CLAUDE_KIT_BUILD_SLOT_DIR", folder)])
}

#[test]
fn a_messages_refusal_covers_that_message_alone_and_outlasts_the_marker() {
    let scratch = Scratch::new("message");
    let env = slot_env(&scratch.path("slots"));
    let scope = vec![scratch.path("crates/a")];
    let inside = scratch.path("crates/a/src/lib.rs");
    let unasked = || -> Sent { unreachable!("no refusal stands, so the transcript is not read") };
    assert_eq!(refusal_of_message(&inside, WRITER, unasked, NOW, &env), Ok(None));
    note_message_refusal(&inside, WRITER, "msg_1", &scope, NOW, &env).expect("noted");
    let late = NOW + 4 * BATCH_REFUSAL_S * MS_PER_SECOND;
    let of = |message: &str, file: &str| refusal_of_message(file, WRITER, || Sent { message: Some(message.to_string()), requested: None }, late, &env).expect("read").is_some();
    assert!(of("msg_1", &inside));
    assert!(!of("msg_2", &inside), "a new message starts over");
    assert!(!of("msg_1", &scratch.path("crates/b/src/lib.rs")), "another crate");
    assert_eq!(refusal_of_message(&inside, "S1|agentB", unasked, late, &env), Ok(None));
    assert_eq!(refusal_of_message(&inside, WRITER, Sent::default, late, &env), Ok(None), "an unread transcript holds nothing back");
}

#[test]
fn a_message_neither_side_can_name_is_over_once_a_later_request_was_made() {
    let scratch = Scratch::new("unnamed");
    let env = slot_env(&scratch.path("slots"));
    let scope = vec![scratch.path("crates/a")];
    let inside = scratch.path("crates/a/src/lib.rs");
    let held = |message: Option<&str>, requested_ms: i64| {
        let sent = Sent { message: message.map(str::to_string), requested: Some(iso_string(requested_ms)) };
        refusal_of_message(&inside, WRITER, || sent, NOW, &env).expect("read").is_some()
    };
    for unnamed in ["", "msg_1"] {
        note_message_refusal(&inside, WRITER, unnamed, &scope, NOW, &env).expect("noted");
        assert!(held(None, NOW - 1), "no request since the refusal: the same message");
        assert!(!held(Some("msg_9"), NOW + 1), "a later request: the message is over");
        assert!(!held(None, NOW - 1), "and its refusal is gone");
    }
    note_message_refusal(&inside, WRITER, "msg_1", &scope, NOW, &env).expect("noted");
    assert!(!held(Some("msg_2"), NOW - 1), "another id is another message, though no request is noted between them");
}

#[test]
fn a_marker_holds_its_writers_scope_until_it_lapses() {
    let scratch = Scratch::new("batch");
    let env = slot_env(&scratch.path("slots"));
    let scope = vec![scratch.path("crates/a"), format!("!{}", scratch.path("crates/a/tests"))];
    let inside = scratch.path("crates/a/src/lib.rs");
    assert_eq!(note_batch_refusal(&inside, "", &scope, "", NOW, &env), Ok(None));
    assert_eq!(note_batch_refusal(&inside, WRITER, &[], "", NOW, &env), Ok(None));
    let noted = note_batch_refusal(&inside, WRITER, &scope, "", NOW, &env).expect("noted").expect("record");
    assert_eq!(noted["ts"], "2023-11-14T22:13:20.000Z");
    assert_eq!(noted["until"], NOW + BATCH_REFUSAL_S * MS_PER_SECOND);
    assert_eq!(refused_earlier_in_batch(&inside, WRITER, NOW, &env), Ok(Some(noted)));
    assert_eq!(refused_earlier_in_batch(&scratch.path("crates/a/tests/t.rs"), WRITER, NOW, &env), Ok(None));
    assert_eq!(refused_earlier_in_batch(&scratch.path("crates/b/src/lib.rs"), WRITER, NOW, &env), Ok(None));
    assert_eq!(refused_earlier_in_batch(&inside, "S1|agentB", NOW, &env), Ok(None));
    assert_eq!(refused_earlier_in_batch(&inside, WRITER, NOW + BATCH_REFUSAL_S * MS_PER_SECOND, &env), Ok(None));
    assert_eq!(std::fs::read_dir(scratch.path("slots/batch-refusals")).expect("folder").count(), 0);
}

#[test]
fn a_half_written_marker_is_kept_while_it_is_fresh() {
    let listed: Value = serde_json::from_str(include_str!("differences.json")).expect("differences");
    assert!(listed.as_array().expect("list").iter().any(|entry| entry["function"] == "refusedEarlierInBatch"));
    let scratch = Scratch::new("batch-half");
    let env = slot_env(&scratch.path("slots"));
    let marker = scratch.write("slots/batch-refusals/half.json", "{\"file\":\"x");
    let inside = scratch.path("crates/a/src/lib.rs");
    let now = kit_base::clock::Clock::system().now_ms;
    assert_eq!(refused_earlier_in_batch(&inside, WRITER, now, &env), Ok(None));
    assert!(Path::new(&marker).exists(), "a fresh record stays for its writer to finish");
    assert_eq!(refused_earlier_in_batch(&inside, WRITER, now + 60_000, &env), Ok(None));
    assert!(!Path::new(&marker).exists(), "a stale one is removed");
}

#[test]
fn a_marker_replaces_what_stands_at_its_name_and_leaves_a_linked_file_alone() {
    let scratch = Scratch::new("batch-link");
    let env = slot_env(&scratch.path("slots"));
    let scope = vec![scratch.path("crates/a")];
    let inside = scratch.path("crates/a/src/lib.rs");
    note_batch_refusal(&inside, WRITER, &scope, "", NOW, &env).expect("noted");
    let folder = scratch.path("slots/batch-refusals");
    let held: Vec<_> = std::fs::read_dir(&folder).expect("folder").flatten().map(|e| e.path()).collect();
    assert_eq!(held.len(), 1, "no temporary file stays");
    let victim = scratch.write("victim.txt", "keep me");
    std::fs::remove_file(&held[0]).expect("marker");
    std::fs::hard_link(&victim, &held[0]).expect("link");
    note_batch_refusal(&inside, WRITER, &scope, "", NOW, &env).expect("noted");
    assert_eq!(std::fs::read_to_string(&victim).expect("victim"), "keep me");
    assert!(refused_earlier_in_batch(&inside, WRITER, NOW, &env).expect("read").is_some());
}

#[test]
fn each_side_reads_the_others_marker_under_the_same_name() {
    let scratch = Scratch::new("batch-js");
    let slots = scratch.path("slots");
    let env = slot_env(&slots);
    let scope = vec![scratch.path("crates/a")];
    let inside = scratch.path("crates/a/src/lib.rs");
    let change = json!({ "replace_all": false, "file_path": inside, "old_string": "a\n\"é\"", "new_string": "b" });
    let edit = edit_key(change.as_object().expect("object"));
    note_batch_refusal(&inside, WRITER, &scope, &edit, NOW, &env).expect("noted");
    let names = || std::fs::read_dir(scratch.path("slots/batch-refusals")).expect("folder").count();
    let module = jspath::slashed(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/broker/batch-refusal.mjs").to_string_lossy());
    let input = json!({ "file": inside, "writer": WRITER, "scope": scope, "now": NOW, "change": change });
    // The JavaScript reads the Rust marker, rewrites it, and leaves a second writer's marker.
    let script = "const [url, input] = process.argv.slice(1); const { pathToFileURL } = await import('node:url'); \
        const js = await import(pathToFileURL(url)); const { change, ...c } = JSON.parse(input); c.edit = js.editKey(change); \
        const read = js.refusedEarlierInBatch(c); js.noteBatchRefusal(c); js.noteBatchRefusal({ ...c, writer: 'S1|agentJs' }); \
        console.log(JSON.stringify(read));";
    let done = Command::new("node")
        .args(["--input-type=module", "-e", script, &module, &input.to_string()])
        .env("CLAUDE_KIT_BUILD_SLOT_DIR", &slots)
        .output()
        .expect("node");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let read: Value = serde_json::from_slice(&done.stdout).expect("json");
    assert_eq!(read["writer"], WRITER);
    assert_eq!(names(), 2);
    let theirs = refused_earlier_in_batch(&inside, "S1|agentJs", NOW, &env).expect("read").expect("marker");
    let ours = refused_earlier_in_batch(&inside, WRITER, NOW, &env).expect("read").expect("marker");
    assert_eq!(ours, read);
    assert_eq!(theirs["ts"], ours["ts"]);
    assert_eq!(theirs["edit"], edit.as_str(), "both sides name one edit alike");
}

#[test]
fn only_the_first_refused_edit_starts_the_batch_over() {
    let scratch = Scratch::new("batch-over");
    let env = slot_env(&scratch.path("slots"));
    let inside = scratch.path("crates/a/src/lib.rs");
    let key = |text: &str| edit_key(json!({ "file_path": inside, "old_string": "x", "new_string": text }).as_object().expect("object"));
    let (first, second) = (key("first"), key("second"));
    assert_eq!(edit_key(json!({ "file_path": inside }).as_object().expect("object")), "");
    note_batch_refusal(&inside, WRITER, &[scratch.path("crates/a")], &first, NOW, &env).expect("noted");
    // A second build with another scope refuses the batch's next edit: that marker names the first edit too.
    let wider = [scratch.path("crates/a"), scratch.path("crates/b")];
    note_batch_refusal(&inside, WRITER, &wider, &second, NOW, &env).expect("noted");
    note_batch_refusal(&inside, "S1|agentB", &wider, &second, NOW, &env).expect("noted");
    assert_eq!(batch_starts_over(WRITER, &second, NOW, &env), Ok(false));
    assert_eq!(batch_starts_over(WRITER, "", NOW, &env), Ok(false));
    assert!(refused_earlier_in_batch(&inside, WRITER, NOW, &env).expect("read").is_some());
    assert_eq!(batch_starts_over(WRITER, &first, NOW, &env), Ok(true));
    assert_eq!(refused_earlier_in_batch(&inside, WRITER, NOW, &env), Ok(None));
    assert!(refused_earlier_in_batch(&inside, "S1|agentB", NOW, &env).expect("read").is_some(), "another writer's marker stands");
}
