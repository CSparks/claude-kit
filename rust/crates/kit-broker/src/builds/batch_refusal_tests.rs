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
fn a_marker_holds_its_writers_scope_until_it_lapses() {
    let scratch = Scratch::new("batch");
    let env = slot_env(&scratch.path("slots"));
    let scope = vec![scratch.path("crates/a"), format!("!{}", scratch.path("crates/a/tests"))];
    let inside = scratch.path("crates/a/src/lib.rs");
    assert_eq!(note_batch_refusal(&inside, "", &scope, NOW, &env), Ok(None));
    assert_eq!(note_batch_refusal(&inside, WRITER, &[], NOW, &env), Ok(None));
    let noted = note_batch_refusal(&inside, WRITER, &scope, NOW, &env).expect("noted").expect("record");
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
fn each_side_reads_the_others_marker_under_the_same_name() {
    let scratch = Scratch::new("batch-js");
    let slots = scratch.path("slots");
    let env = slot_env(&slots);
    let scope = vec![scratch.path("crates/a")];
    let inside = scratch.path("crates/a/src/lib.rs");
    note_batch_refusal(&inside, WRITER, &scope, NOW, &env).expect("noted");
    let names = || std::fs::read_dir(scratch.path("slots/batch-refusals")).expect("folder").count();
    let module = jspath::slashed(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/broker/batch-refusal.mjs").to_string_lossy());
    let input = json!({ "file": inside, "writer": WRITER, "scope": scope, "now": NOW });
    // The JavaScript reads the Rust marker, rewrites it, and leaves a second writer's marker.
    let script = "const [url, input] = process.argv.slice(1); const { pathToFileURL } = await import('node:url'); \
        const js = await import(pathToFileURL(url)); const c = JSON.parse(input); \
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
}
