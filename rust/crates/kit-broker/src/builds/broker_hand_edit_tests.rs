//! The cases of hooks/lib/broker-hand-edit.test.mjs that are this module's own (which paths a live lane owns is
//! `liveLaneOfFile`'s), and the warning's text against the JavaScript's on one fixture repository.

use std::path::Path;
use std::process::Command;

use kit_base::Env;
use serde_json::{json, Value};

use super::*;
use crate::scratch::Scratch;

const NOW: i64 = 1_700_000_000_000;

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

struct Fixture {
    scratch: Scratch,
    root: String,
    env: Env,
    turns: TurnStore,
}

fn fixture() -> Fixture {
    let scratch = Scratch::new("hand-edit");
    let root = jspath::realpath(&scratch.root()).expect("real root");
    let done = Command::new("git").args(["init", "-q"]).current_dir(&root).output().expect("git");
    assert!(done.status.success(), "git init");
    scratch.write(".ai/config.yml", "broker:\n  repos:\n    - name: app\n      path: .\n");
    scratch.write("src/lib.rs", "");
    scratch.write("target/broker/queue/j-1.json", r#"{"id":"j-1"}"#);
    let turns = TurnStore { dir: scratch.path("turns"), uid: None, dry_run: false };
    Fixture { scratch, root, env: Env::from_process(), turns }
}

fn warning(f: &Fixture, session: &str, live: Option<LiveLane>) -> Option<String> {
    let file = jspath::join(Style::native(), &[&f.root, "src", "lib.rs"]);
    let lane = move |_: &str, rel: &str| {
        assert_eq!(jspath::slashed(rel), "src/lib.rs");
        live.clone()
    };
    let kit_root = jspath::join(Style::native(), &[env!("CARGO_MANIFEST_DIR"), "..", "..", ".."]);
    hand_edit_warning(&HandEdit {
        file: &file,
        session_id: session,
        repo: Some(&f.root),
        cwd: &f.root,
        kit_root: &kit_root,
        now_ms: NOW,
        env: &f.env,
        turns: &f.turns,
        live_lane: &lane,
    })
}

fn live(f: &Fixture, pid: u32) -> LiveLane {
    LiveLane { lane: None, held: json!({ "pid": pid }), home: jspath::join(Style::native(), &[&f.root, "target", "broker"]) }
}

#[test]
fn each_session_hears_it_once() {
    let f = fixture();
    let first = warning(&f, "sess-1", Some(live(&f, 42))).expect("warning");
    assert!(first.contains("pid 42, root lane"), "{first}");
    assert!(first.contains("1 job(s) wait"), "{first}");
    assert_eq!(warning(&f, "sess-1", Some(live(&f, 42))), None);
    assert!(warning(&f, "sess-2", Some(live(&f, 42))).is_some());
    let kept: Value = f.turns.read(&f.root, WARNED_SLOT).expect("state");
    assert_eq!(kept, json!({ "sess-1:root": NOW, "sess-2:root": NOW }));
}

#[test]
fn no_live_lane_says_nothing_and_marks_nothing() {
    let f = fixture();
    assert_eq!(warning(&f, "sess-3", None), None);
    assert_eq!(f.turns.read(&f.root, WARNED_SLOT), None);
}

#[test]
fn the_text_is_the_javascripts() {
    let f = fixture();
    let module = jspath::slashed(&text(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../hooks/lib/broker-hand-edit.mjs")));
    let file = jspath::join(Style::native(), &[&f.root, "src", "lib.rs"]);
    // The daemon's lock names the node process itself, so it is live while the warning is built.
    let script = "const [url, root, file] = process.argv.slice(1); const fs = await import('node:fs'); const os = await import('node:os'); \
        const { pathToFileURL } = await import('node:url'); \
        fs.writeFileSync(root + '/target/broker/broker.lock', JSON.stringify({ pid: process.pid, host: os.hostname() })); \
        fs.mkdirSync(root + '/src', { recursive: true }); fs.writeFileSync(root + '/Cargo.toml', '[package]\\nname = \"x\"\\n'); \
        const { execFileSync } = await import('node:child_process'); execFileSync('git', ['-C', root, 'add', 'Cargo.toml']); \
        const { handEditWarning } = await import(pathToFileURL(url)); \
        console.log(JSON.stringify({ pid: process.pid, text: handEditWarning(file, 'js', root) }));";
    let done = Command::new("node")
        .args(["--input-type=module", "-e", script, &module, &f.root, &file])
        .env("CLAUDE_KIT_TURN_STATE", f.scratch.path("js-turns"))
        .output()
        .expect("node");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let out: Value = serde_json::from_slice(&done.stdout).expect("json");
    let pid = u32::try_from(out["pid"].as_u64().expect("pid")).expect("pid");
    assert_eq!(warning(&f, "rust", Some(live(&f, pid))).as_deref(), out["text"].as_str());
}
