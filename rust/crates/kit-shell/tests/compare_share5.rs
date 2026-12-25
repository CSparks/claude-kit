//! Share 5 of kit-shell gives the same answers as the JavaScript it ports.

mod common;

use kit_shell::judges::identical_renames::identical_rename_targets;
use serde_json::{json, Value};

fn answer(name: &str, input: &str) -> Value {
    match name {
        "identicalRenameTargets" => {
            let mut found: Vec<String> = identical_rename_targets(&input.replace('\n', "\0")).into_iter().collect();
            found.sort();
            json!(found)
        }
        other => panic!("no Rust twin for {other}"),
    }
}

#[test]
fn share5_agrees_with_javascript() {
    common::compare("share5", answer);
}
