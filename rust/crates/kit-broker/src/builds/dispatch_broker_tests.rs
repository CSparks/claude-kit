//! The lane cases of hooks/dispatch-broker.test.mjs, and each answer against the JavaScript's on one fixture repository.

use std::path::Path;
use std::process::Command;

use kit_base::Env;
use serde_json::{json, Value};

use super::*;
use crate::scratch::Scratch;

struct Fixture {
    scratch: Scratch,
    root: String,
}

fn git(dir: &str, args: &[&str]) {
    let done = Command::new("git").args(args).current_dir(dir).output().expect("git");
    assert!(done.status.success(), "git {args:?}");
}

/// A root lane and a `fw` submodule lane, both holding a live lock under this process.
fn fixture() -> Fixture {
    let scratch = Scratch::new("lanes");
    let root = jspath::realpath(&scratch.root()).expect("real root");
    git(&root, &["init", "-q"]);
    scratch.write(".ai/config.yml", "broker:\n  repos:\n    - name: app\n      path: .\n    - name: fw\n      path: fw\n      submodule: true\n");
    scratch.write("Cargo.toml", "[workspace]\n");
    scratch.write("src/main.rs", "include!(\"table.inc\");\nconst HELP: &str = include_str!(\"help.txt\");\n");
    scratch.write("src/table.inc", "const N: u8 = 1;\n");
    scratch.write("src/help.txt", "help\n");
    git(&root, &["add", "Cargo.toml", "src"]);
    let lock = json!({ "pid": std::process::id(), "host": hostname() }).to_string();
    scratch.write("target/broker/broker.lock", &lock);
    scratch.write("target/broker/lanes/fw/broker.lock", &lock);
    Fixture { scratch, root }
}

const PATHS: [&str; 6] = ["src/lib.rs", "fw/crates/a/src/lib.rs", "docs/x.md", "src/help.txt", "src/table.inc", "fw/notes.md"];

fn lane_name(live: Option<LiveLane>) -> Value {
    live.map_or(Value::Null, |l| json!(l.lane.unwrap_or_else(|| "root".to_string())))
}

#[test]
fn a_path_blocks_only_on_the_lane_that_owns_a_build_input() {
    let f = fixture();
    let env = Env::from_process();
    let lane = |rel: &str| lane_name(live_lane_of_file(&f.root, rel, &env));
    assert_eq!(lane("src/lib.rs"), json!("root"));
    assert_eq!(lane("fw/crates/a/src/lib.rs"), json!("fw"));
    assert_eq!(lane("src/table.inc"), json!("root"), "an include!() target is a build input");
    assert_eq!(lane("src/help.txt"), Value::Null, "an include_str!() target is data");
    assert_eq!(lane("docs/x.md"), Value::Null);
    assert_eq!(lane_name(blocking_lane("[paths: docs/x.md, fw/a.rs]", &f.root, &env)), json!("fw"));
    assert_eq!(lane_name(blocking_lane("[paths: docs/x.md]", &f.root, &env)), Value::Null);
    assert_eq!(lane_name(blocking_lane("no paths", &f.root, &env)), json!("root"));
    assert!(live_broker(&f.root, &env).is_some());
}

#[test]
fn a_dead_lock_and_an_unbrokered_tree_block_nothing() {
    let f = fixture();
    let env = Env::from_process();
    let dead = json!({ "pid": 999_999_999, "host": hostname() }).to_string();
    f.scratch.write("target/broker/broker.lock", &dead);
    assert_eq!(live_broker(&f.root, &env), None);
    assert_eq!(live_lane_of_file(&f.root, "src/lib.rs", &env), None);
    f.scratch.write(".ai/config.yml", "name: x\n");
    assert_eq!(broker_config(&f.root, &env), None);
    assert_eq!(blocking_lane("no paths", &f.root, &env), None);
}

#[test]
fn it_agrees_with_the_javascript_on_every_path() {
    let f = fixture();
    let env = Env::from_process();
    let module = jspath::slashed(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../hooks/dispatch-broker.mjs").to_string_lossy());
    let script = "const [, url, root, paths] = process.argv.slice(1); const { pathToFileURL } = await import('node:url'); \
        const js = await import(pathToFileURL(url)); const name = (l) => (l ? l.lane || 'root' : null); \
        console.log(JSON.stringify(JSON.parse(paths).flatMap((p) => [name(js.liveLaneOfFile(root, p)), name(js.blockingLane(`[paths: ${p}]`, root))])));";
    let done = Command::new("node")
        .args(["--input-type=module", "-e", script, "list", &module, &f.root, &json!(PATHS).to_string()])
        .output()
        .expect("node");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let expected: Vec<Value> = serde_json::from_slice(&done.stdout).expect("json");
    let ours: Vec<Value> = PATHS
        .iter()
        .flat_map(|p| [lane_name(live_lane_of_file(&f.root, p, &env)), lane_name(blocking_lane(&format!("[paths: {p}]"), &f.root, &env))])
        .collect();
    assert_eq!(ours, expected);
}
