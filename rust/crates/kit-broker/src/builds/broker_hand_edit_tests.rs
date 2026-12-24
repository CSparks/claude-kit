//! The cases of hooks/lib/broker-hand-edit.test.mjs, the listed difference, and the warning's text against the
//! JavaScript's on one fixture repository.

use std::path::Path;
use std::process::Command;

use kit_base::Env;
use serde_json::{json, Value};

use super::*;
use crate::lock::hostname;
use crate::scratch::Scratch;

const NOW: i64 = 1_700_000_000_000;
const CONFIG: &str = "broker:\n  repos:\n    - name: app\n      path: .\n";
const REFUSED: &str = "broker:\n  repos:\n    - name: app\n      path: .\n      remote: none\n      pre_push: true\n";

struct Fixture {
    scratch: Scratch,
    root: String,
    env: Env,
    turns: TurnStore,
}

fn git(dir: &str, args: &[&str]) {
    let done = Command::new("git").args(args).current_dir(dir).output().expect("git");
    assert!(done.status.success(), "git {args:?}");
}

fn fixture() -> Fixture {
    let scratch = Scratch::new("hand-edit");
    let root = jspath::realpath(&scratch.root()).expect("real root");
    git(&root, &["init", "-q"]);
    scratch.write(".ai/config.yml", CONFIG);
    scratch.write("Cargo.toml", "[package]\nname = \"x\"\n");
    scratch.write("src/lib.rs", "");
    git(&root, &["add", "Cargo.toml"]);
    scratch.write("target/broker/queue/j-1.json", r#"{"id":"j-1"}"#);
    scratch.write("target/broker/broker.lock", &json!({ "pid": std::process::id(), "host": hostname() }).to_string());
    let turns = TurnStore { dir: scratch.path("turns"), uid: None, dry_run: false };
    Fixture { scratch, root, env: Env::from_process(), turns }
}

fn kit_root() -> String {
    jspath::join(Style::native(), &[env!("CARGO_MANIFEST_DIR"), "..", "..", ".."])
}

fn asked<T>(f: &Fixture, session: &str, rel: &str, ask: impl FnOnce(&HandEdit) -> T) -> T {
    let file = jspath::join(Style::native(), &[&f.root, rel]);
    let kit = kit_root();
    ask(&HandEdit { file: &file, session_id: session, repo: Some(&f.root), cwd: &f.root, kit_root: &kit, now_ms: NOW, env: &f.env, turns: &f.turns })
}

fn warning(f: &Fixture, session: &str, rel: &str) -> Option<String> {
    asked(f, session, rel, hand_edit_warning)
}

#[test]
fn each_session_hears_it_once() {
    let f = fixture();
    let first = warning(&f, "sess-1", "src/lib.rs").expect("warning");
    assert!(first.contains(&format!("pid {}, root lane", std::process::id())), "{first}");
    assert!(first.contains("1 job(s) wait"), "{first}");
    assert_eq!(warning(&f, "sess-1", "src/lib.rs"), None);
    assert!(warning(&f, "sess-2", "src/lib.rs").is_some());
    assert_eq!(f.turns.read(&f.root, WARNED_SLOT), Some(json!({ "sess-1:root": NOW, "sess-2:root": NOW })));
}

#[test]
fn a_doc_and_a_tree_with_no_live_lane_say_nothing_and_mark_nothing() {
    let f = fixture();
    assert_eq!(warning(&f, "sess-3", "README.md"), None);
    std::fs::remove_file(f.scratch.path("target/broker/broker.lock")).expect("lock");
    assert_eq!(warning(&f, "sess-3", "src/lib.rs"), None);
    assert_eq!(f.turns.read(&f.root, WARNED_SLOT), None);
}

#[test]
fn a_config_that_cannot_be_read_does_not_use_up_the_warning() {
    let listed: Value = serde_json::from_str(include_str!("differences.json")).expect("differences");
    assert_eq!(listed[0]["function"], "handEditWarning");
    let f = fixture();
    let live = LiveLane { lane: None, held: json!({ "pid": 1 }), home: f.scratch.path("target/broker") };
    f.scratch.write(".ai/config.yml", REFUSED);
    assert!(read_broker_config(&f.root, None, &f.env).is_err(), "the fixture config is refused");
    assert_eq!(asked(&f, "sess-4", "src/lib.rs", |edit| warn_once(&f.root, &live, edit)), None);
    assert_eq!(f.turns.read(&f.root, WARNED_SLOT), None);
    f.scratch.write(".ai/config.yml", CONFIG);
    assert!(warning(&f, "sess-4", "src/lib.rs").is_some());
}

#[test]
fn an_ordinary_config_still_warns_only_once() {
    let f = fixture();
    let live = LiveLane { lane: None, held: json!({ "pid": 1 }), home: f.scratch.path("target/broker") };
    assert!(asked(&f, "sess-5", "src/lib.rs", |edit| warn_once(&f.root, &live, edit)).is_some());
    assert_eq!(asked(&f, "sess-5", "src/lib.rs", |edit| warn_once(&f.root, &live, edit)), None);
}

#[test]
fn the_text_is_the_javascripts() {
    let f = fixture();
    let module = jspath::slashed(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../hooks/lib/broker-hand-edit.mjs").to_string_lossy());
    let file = jspath::join(Style::native(), &[&f.root, "src", "lib.rs"]);
    let script = "const [, url, root, file] = process.argv.slice(1); const { pathToFileURL } = await import('node:url'); \
        const { handEditWarning } = await import(pathToFileURL(url)); console.log(JSON.stringify(handEditWarning(file, 'js', root)));";
    let done = Command::new("node")
        .args(["--input-type=module", "-e", script, "list", &module, &f.root, &file])
        .env("CLAUDE_KIT_TURN_STATE", f.scratch.path("js-turns"))
        .output()
        .expect("node");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let theirs: Value = serde_json::from_slice(&done.stdout).expect("json");
    assert_eq!(warning(&f, "rust", "src/lib.rs").as_deref(), theirs.as_str());
}
