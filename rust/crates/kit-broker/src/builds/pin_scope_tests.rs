//! A pin delta's crates against the JavaScript's on one fixture repository.

use std::path::Path;
use std::process::Command;

use kit_base::jspath;
use kit_base::Env;
use serde_json::{json, Value};

use super::*;
use crate::scratch::Scratch;

#[test]
fn files_map_to_their_nearest_package_as_the_javascript_maps_them() {
    let scratch = Scratch::new("pin");
    let root = scratch.root();
    let run = |args: &[&str]| {
        let done = Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args).current_dir(&root).output().expect("git");
        assert!(done.status.success(), "git {args:?}");
    };
    scratch.write("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n");
    scratch.write("crates/a/Cargo.toml", "[package]\nname = \"a\"\n\n[dependencies]\nname = \"no\"\n");
    scratch.write("crates/b/Cargo.toml", "[lib]\npath = \"x.rs\"\n[package]\n  name = \"bee\"\n");
    scratch.write("crates/a/src/lib.rs", "");
    run(&["init", "-q"]);
    run(&["add", "."]);
    run(&["commit", "-q", "-m", "x"]);
    let env = Env::from_process();
    let files = ["crates/a/src/lib.rs", "crates\\b\\x.rs", "Cargo.lock", "docs/x.rs", "README.MD", "crates/a/Cargo.toml"];
    let ours = changed_crates(&root, &["HEAD"], &files, &env);
    assert_eq!(ours.crates, ["a", "bee"]);
    assert_eq!(ours.unmapped, ["Cargo.lock"]);
    let module = jspath::slashed(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/broker/pin-scope.mjs").to_string_lossy());
    let script = "const [, url, root, files] = process.argv.slice(1); const { pathToFileURL } = await import('node:url'); \
        const js = await import(pathToFileURL(url)); const c = js.changedCrates(root, ['HEAD'], JSON.parse(files)); \
        console.log(JSON.stringify([[...c.crates], c.unmapped, [...js.submoduleCrates(root, 'HEAD')]]));";
    let done = Command::new("node")
        .args(["--input-type=module", "-e", script, "list", &module, &root, &json!(files).to_string()])
        .output()
        .expect("node");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let theirs: Value = serde_json::from_slice(&done.stdout).expect("json");
    assert_eq!(json!([ours.crates, ours.unmapped, submodule_crates(&root, "HEAD", &env)]), theirs);
}
