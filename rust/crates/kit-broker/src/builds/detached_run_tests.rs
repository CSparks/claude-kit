//! `locate_run` against the JavaScript's on a fixture of a checkout with a submodule entry.

use std::path::Path;
use std::process::Command;

use kit_base::Env;
use serde_json::{json, Value};

use super::*;
use crate::scratch::Scratch;

#[test]
fn a_submodule_path_that_leaves_the_checkout_is_not_searched() {
    let scratch = Scratch::new("runs-out");
    scratch.write("outside/target/broker/runs/run-x.json", r#"{"id":"run-x"}"#);
    let outside = jspath::slashed(&scratch.path("outside"));
    scratch.write("repo/fw/target/broker/runs/run-b.json", r#"{"id":"run-b"}"#);
    let root = jspath::realpath(&scratch.path("repo")).expect("real root");
    let done = Command::new("git").args(["init", "-q"]).current_dir(&root).output().expect("git");
    assert!(done.status.success());
    let listed: String = ["../outside", &outside, "//server/share", "/abs", "fw"]
        .iter()
        .enumerate()
        .map(|(i, path)| format!("[submodule \"s{i}\"]\n\tpath = {path}\n\turl = x\n"))
        .collect();
    scratch.write("repo/.gitmodules", &listed);
    let env = Env::from_process();
    let (record, roots) = locate_run(&root, "run-x", &env);
    assert_eq!(record, None);
    assert_eq!(roots.len(), 2, "{roots:?}");
    assert!(locate_run(&root, "run-b", &env).0.is_some());
}

/// A folder link: a junction on Windows, which needs no privilege.
fn link(target: &str, at: &str) {
    #[cfg(windows)]
    {
        let done = Command::new("cmd").args(["/c", "mklink", "/J", at, target]).output().expect("mklink");
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, at).expect("link");
}

#[test]
fn a_link_in_a_submodule_path_does_not_lead_out_of_the_checkout() {
    let scratch = Scratch::new("runs link Chris Sparks");
    scratch.write("outside/fw/target/broker/runs/run-x.json", r#"{"id":"run-x"}"#);
    scratch.write("repo/real/fw/target/broker/runs/run-b.json", r#"{"id":"run-b"}"#);
    let root = jspath::realpath(&scratch.path("repo")).expect("real root");
    let done = Command::new("git").args(["init", "-q"]).current_dir(&root).output().expect("git");
    assert!(done.status.success());
    link(&scratch.path("outside"), &scratch.path("repo/out"));
    link(&scratch.path("repo/real"), &scratch.path("repo/in"));
    scratch.write("repo/.gitmodules", "[submodule \"a\"]\n\tpath = out/fw\n\turl = x\n[submodule \"b\"]\n\tpath = in/fw\n\turl = y\n");
    let env = Env::from_process();
    assert_eq!(locate_run(&root, "run-x", &env).0, None);
    assert!(locate_run(&root, "run-b", &env).0.is_some(), "a link that stays inside is followed");
}

#[test]
fn a_run_is_found_in_the_checkout_and_in_its_submodules_as_the_javascript_finds_it() {
    let scratch = Scratch::new("runs");
    let root = jspath::realpath(&scratch.root()).expect("real root");
    let done = Command::new("git").args(["init", "-q"]).current_dir(&root).output().expect("git");
    assert!(done.status.success());
    scratch.write(".gitmodules", "[submodule \"fw\"]\n\tpath = fw\n\turl = x\n[submodule \"gone\"]\n\tpath = gone\n\turl = y\n");
    scratch.write("target/broker/runs/run-a.json", r#"{"id":"run-a","exit":0}"#);
    scratch.write("fw/target/broker/runs/run-b.json", r#"{"id":"run-b"}"#);
    let env = Env::from_process();
    let ids = ["run-a", "run-b", "run-missing"];
    let ours: Vec<Value> = ids.iter().map(|id| {
        let (record, roots) = locate_run(&root, id, &env);
        json!({ "record": record, "roots": roots })
    }).collect();
    assert_eq!(ours[0]["record"]["exit"], 0);
    assert_eq!(ours[1]["record"]["id"], "run-b");
    assert_eq!(ours[2]["record"], Value::Null);
    let module = jspath::slashed(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/broker/detached-run.mjs").to_string_lossy());
    let script = "const [, url, root, ids] = process.argv.slice(1); const { pathToFileURL } = await import('node:url'); \
        const { locateRun } = await import(pathToFileURL(url)); console.log(JSON.stringify(JSON.parse(ids).map((id) => locateRun(root, id))));";
    let done = Command::new("node")
        .args(["--input-type=module", "-e", script, "list", &module, &root, &json!(ids).to_string()])
        .output()
        .expect("node");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let theirs: Vec<Value> = serde_json::from_slice(&done.stdout).expect("json");
    assert_eq!(ours, theirs);
}
