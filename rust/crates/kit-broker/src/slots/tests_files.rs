//! The record files, read and written by both sides on fixture folders.

use std::path::Path;
use std::time::{Duration, SystemTime};

use kit_base::Env;
use serde_json::{json, Value};

use super::build_inputs::include_targets;
use super::build_slot_store::live_holds;
use super::build_write_hold::{build_hold_conflict, build_hold_message, compiling_holds, HoldContext, Refusal};
use super::cargo_scope::has_tracked_cargo;
use super::cargo_scope_dirs::compiled_scope;
use super::cargo_targets::test_file_unread;
use super::finished_ack::{ack_agent, read_acks};
use super::git::{git, rev_parse, show_files};
use super::submissions::{read_submissions, submitted_job};
use super::subtree::live_tree_holder;
use super::tests_support::{kit_root, node, strings};
use super::write_window::{hold_windows_in_flight, open_window, settle_windows, window_for, Place};
use crate::scratch::Scratch;

const NOW: i64 = 1_798_133_971_000;

fn env_with(slots: &str) -> Env {
    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_BUILD_SLOT_DIR", slots);
    env
}

fn windows_of(slots: &str) -> Vec<(String, String)> {
    let dir = Path::new(slots).join("windows");
    let mut found: Vec<(String, String)> = std::fs::read_dir(dir)
        .expect("windows")
        .map(|e| e.expect("entry"))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(e.path()).expect("record")))
        .collect();
    found.sort();
    found
}

fn age(path: &str, by: Duration) {
    let file = std::fs::File::options().write(true).open(path).expect("record");
    file.set_modified(SystemTime::now() - by).expect("mtime");
}

/// A fresh and an old unreadable record of each kind.
fn torn_records(slots: &Scratch) -> [String; 4] {
    let records = [
        slots.write("slot-1", "{\"pid\":"),
        slots.write("slot-2", "{\"pid\":"),
        slots.write("windows/fresh.json", ""),
        slots.write("windows/old.json", ""),
    ];
    for old in [&records[1], &records[3]] {
        age(old, Duration::from_secs(60));
    }
    records
}

#[test]
fn a_fresh_unreadable_record_is_kept_and_held() {
    let (mine, theirs) = (Scratch::new("torn-rs"), Scratch::new("torn-js"));
    let tree = Scratch::new("torn-tree");
    let file = tree.write("src/lib.rs", "");
    let (records, their_records) = (torn_records(&mine), torn_records(&theirs));
    let (env, cwd, root) = (env_with(&mine.root()), tree.root(), kit_root());
    let never = |_: &str| false;
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).expect("clock").as_millis() as i64;
    let at = HoldContext { cwd: &cwd, env: &env, kit_root: &root, now_ms: now, unreachable: &never };

    let holds = live_holds(&mine.root(), now).expect("holds");
    let held = build_hold_conflict(&file, "S|a", None, at).expect("holds").is_some();
    let window = window_for(&file, now, Place { cwd: &cwd, env: &env }).expect("windows");
    let answered = node(
        "process.env.CLAUDE_KIT_BUILD_SLOT_DIR = input.slots;\n\
         const s = await import('./scripts/broker/build-slot-store.mjs');\n\
         const h = await import('./hooks/lib/build-write-hold.mjs');\n\
         const w = await import('./scripts/broker/write-window.mjs');\n\
         console.log(JSON.stringify([s.liveHolds(), !!h.buildHoldConflict({ file: input.file, writer: 'S|a' }), w.windowFor({ file: input.file })]));",
        &json!({ "slots": theirs.root(), "file": file }),
    );

    assert_eq!(json!([holds, held, window]), answered);
    assert_eq!(answered, json!([[{ "name": "slot-1", "unreadable": true }], true, null]));
    let kept = |paths: &[String; 4]| paths.each_ref().map(|p| Path::new(p).exists());
    assert_eq!(kept(&records), [true, false, true, false]);
    assert_eq!(kept(&their_records), kept(&records));
}

#[test]
fn windows_written_here_match_the_javascript_byte_for_byte() {
    let (mine, theirs) = (Scratch::new("win-rs"), Scratch::new("win-js"));
    let file = mine.path("crate/src/Lib.rs");
    let other = mine.path("crate/src/other.rs");
    let third = mine.path("crate/src/third.rs");
    let cwd = mine.root();
    node(
        "process.env.CLAUDE_KIT_BUILD_SLOT_DIR = input.slots; const w = await import('./scripts/broker/write-window.mjs');\n\
         const { file, other, third, now } = input;\n\
         w.openWindow({ file, writer: 'S|a', seconds: 10, kind: 'refused', now });\n\
         w.openWindow({ file, writer: 'S|a', seconds: 90, kind: 'free', now: now + 500 });\n\
         w.holdWindowsInFlight({ file, writer: 'S|a', now: now + 1000 });\n\
         w.settleWindows({ file: other, writer: 'S|a', now: now + 2000 });\n\
         w.holdWindowsInFlight({ file: third, writer: 'S|a', now: now + 5000 });\n\
         w.settleWindows({ file, writer: 'S|a', now: now + 6000 }); console.log('0');",
        &json!({ "slots": theirs.root(), "file": file, "other": other, "third": third, "now": NOW }),
    );
    let env = env_with(&mine.root());
    let at = Place { cwd: &cwd, env: &env };
    open_window(&file, "S|a", 10, "refused", NOW, at).expect("open");
    open_window(&file, "S|a", 90, "free", NOW + 500, at).expect("open");
    hold_windows_in_flight(&file, "S|a", 240, NOW + 1000, at).expect("hold");
    settle_windows(&other, "S|a", 30, NOW + 2000, at).expect("settle");
    let begun = |path: &str| window_for(path, NOW + 5000, at).expect("read").expect("a window")["begun"].as_f64();
    assert_eq!((begun(&file), begun(&other)), (Some(NOW as f64), None), "a second look at one edit keeps when it began; a landed one has none");
    hold_windows_in_flight(&third, "S|a", 240, NOW + 5000, at).expect("hold");
    assert_eq!(begun(&third), Some((NOW + 5000) as f64));
    settle_windows(&file, "S|a", 30, NOW + 6000, at).expect("settle");
    assert_eq!(windows_of(&mine.root()), windows_of(&theirs.root()));
    assert!(window_for(&file, NOW + 5000, at).expect("read").is_some());
    std::fs::write(mine.path("windows/torn.json"), "{\"file\": \"x").expect("torn");
    assert!(window_for(&file, NOW + 900_000, at).expect("read").is_none());
    assert!(windows_of(&mine.root()).is_empty(), "closed and torn windows are deleted");
}

#[test]
fn a_live_hold_is_read_and_refused_as_the_javascript_refuses_it() {
    let slots = Scratch::new("holds");
    let tree = Scratch::new("tree");
    tree.write("Cargo.toml", "[package]\nname = \"p\"\n");
    let file = tree.write("src/lib.rs", "");
    let pid = std::process::id();
    let input = json!({ "slots": slots.root(), "root": tree.root(), "file": file, "pid": pid, "now": NOW, "kit": kit_root() });
    node(
        "import { writeFileSync } from 'node:fs'; import { hostname } from 'node:os'; import { join } from 'node:path';\n\
         const hold = { pid: input.pid, host: hostname(), label: `${input.root}: cargo test`, cwd: input.root, jobs: 4, ts: new Date(input.now - 12400).toISOString(),\n\
         writer: 'S|b', scope: [input.root], scopeVia: { [input.root]: 'p -> q' }, scopeReason: 'why' };\n\
         writeFileSync(join(input.slots, 'slot-1'), JSON.stringify(hold)); writeFileSync(join(input.slots, 'slot-2'), '{\"pid\":');\n\
         writeFileSync(join(input.slots, 'slot-3'), JSON.stringify({ ...hold, pid: 999999999 })); console.log('0');",
        &input,
    );
    let env = env_with(&slots.root());
    let never = |_: &str| false;
    let root = kit_root();
    let cwd = tree.root();
    let at = HoldContext { cwd: &cwd, env: &env, kit_root: &root, now_ms: NOW, unreachable: &never };
    let holds = compiling_holds(&file, None, at).expect("holds");
    assert_eq!(holds.len(), 1);
    assert_eq!(live_holds(&slots.root(), NOW).expect("holds").len(), 1);
    assert!(!Path::new(&slots.path("slot-2")).exists() && !Path::new(&slots.path("slot-3")).exists());
    let theirs = node(
        "process.env.CLAUDE_KIT_BUILD_SLOT_DIR = input.slots; Date.now = () => input.now;\n\
         const m = await import('./hooks/lib/build-write-hold.mjs'); process.chdir(input.root);\n\
         const hold = m.compilingHolds({ file: input.file })[0];\n\
         console.log(JSON.stringify(m.buildHoldMessage({ file: 'src/lib.rs', absFile: input.file, hold, footer: 'F', writer: 'S|a', extra: ['more'] })));",
        &input,
    );
    let conflict = |writer: &str, holder: &str| {
        let mut hold = holds[0].clone();
        hold["writer"] = Value::from(holder);
        build_hold_conflict(&file, writer, Some(&[hold]), at).expect("holds").is_some()
    };
    assert!(conflict("S|a", "S|b") && !conflict("S|b", "S|b"));
    assert!(!conflict("S|a", "S|") && conflict("T|a", "S|"));
    let extra = strings(&["more"]);
    let mine = build_hold_message(&Refusal { file: "src/lib.rs", abs_file: &file, hold: &holds[0], footer: "F", writer: "S|a", extra: &extra }, at);
    assert_eq!(Value::from(mine), theirs);
}

#[test]
fn a_test_file_no_selected_target_reads_is_unread() {
    let tree = Scratch::new("targets");
    tree.write("Cargo.toml", "[package]\nname = \"p\"\n");
    tree.write("tests/a.rs", "mod shared;\n");
    tree.write("tests/shared.rs", "");
    let other = tree.write("tests/other.rs", "");
    let targets = json!({ "tests": ["a"] });
    assert!(test_file_unread(&other, Some(&targets)));
    assert!(!test_file_unread(&tree.path("tests/shared.rs"), Some(&targets)));
    assert!(!test_file_unread(&tree.path("tests/a.rs"), Some(&targets)));
    assert!(!test_file_unread(&tree.path("src/lib.rs"), Some(&targets)));
    assert!(!test_file_unread(&other, None));
    tree.write("Cargo.toml", "[package]\n  [[test]]\n");
    assert!(!test_file_unread(&other, Some(&targets)));
}

/// KIT-T2575: a selected test with a path attribute holds what it loads, not every test file.
#[test]
fn a_path_attribute_holds_only_the_file_it_loads() {
    let tree = Scratch::new("targets-path");
    tree.write("Cargo.toml", "[package]\nname = \"p\"\n");
    tree.write("tests/a.rs", "#[path = \"a/near.rs\"]\nmod near;\n");
    let near = tree.write("tests/a/near.rs", "mod under;\n");
    tree.write("examples/show.rs", "#[path = \"../tests/b/seen.rs\"]\nmod seen;\n");
    let other = tree.write("tests/b/crowd.rs", "");
    let targets = json!({ "tests": ["a"] });
    assert!(test_file_unread(&other, Some(&targets)), "no selected target loads it");
    assert!(!test_file_unread(&near, Some(&targets)));
    assert!(!test_file_unread(&tree.path("tests/a/under.rs"), Some(&targets)), "a new file a loaded one names");
    let seen = tree.write("tests/b/seen.rs", "");
    assert!(test_file_unread(&seen, Some(&targets)));
    assert!(!test_file_unread(&seen, Some(&json!({ "tests": ["a"], "examples": ["show"] }))), "a selected example loads it");
    tree.write("tests/a.rs", "include!(\"b/crowd.rs\");\n");
    assert!(!test_file_unread(&other, Some(&targets)), "what an include reads is not followed");
}

#[test]
fn cargo_and_git_reads_match_the_javascript() {
    let ws = Scratch::new("ws with space");
    ws.write("Cargo.toml", "[workspace]\nmembers = [\"a\"]\nresolver = \"2\"\n");
    ws.write("a/Cargo.toml", "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[dependencies]\nb = { path = \"../b\" }\n");
    ws.write("b/Cargo.toml","[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    ws.write("a/src/lib.rs", "");
    ws.write("b/src/lib.rs", "");
    let root = kit_base::jspath::realpath(&ws.root()).expect("real path");
    let env = Env::from_process();
    for command in [vec!["test", "-p", "a"], vec!["build", "--manifest-path", "a/Cargo.toml"]] {
        let got = compiled_scope(&strings(&command), &root, "cargo", &env);
        let theirs = node(
            "const s = await import('./scripts/broker/cargo-scope-dirs.mjs'); console.log(JSON.stringify(s.compiledScope(input.args, input.cwd)));",
            &json!({ "args": command, "cwd": root }),
        );
        let mine = json!({ "scope": got.scope, "via": got.via, "reason": got.reason, "crates": got.crates, "targetDir": got.target_dir });
        assert_eq!(mine, theirs, "{command:?}");
    }
    assert!(!has_tracked_cargo(&root, &env));
    ws.write("a/src/inc.rs", "include!(\"../gen/x.in\");\ninclude_str!(\"y.txt\");\n");
    assert_eq!(git(&["init", "-q"], &root, &env).code, 0);
    assert_eq!(git(&["add", "Cargo.toml", "a", "b"], &root, &env).code, 0);
    assert!(has_tracked_cargo(&root, &env));
    let theirs = node(
        "const i = await import('./scripts/broker/build-inputs.mjs'); const s = await import('./scripts/broker/cargo-scope.mjs');\n\
         console.log(JSON.stringify([i.includeTargets(input), s.hasTrackedCargo(input)]));",
        &json!(root),
    );
    assert_eq!(json!([include_targets(&root, &env), true]), theirs);
    let head = rev_parse(&kit_root(), "HEAD", &env);
    assert_eq!(head.len(), 40);
    let shown = show_files(&kit_root(), "HEAD", &["rust/README.md", "rust/crates", "no-such", "rust/Cargo.toml"], &env);
    let paths: Vec<&str> = shown.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, ["rust/README.md", "rust/Cargo.toml"]);
    assert!(shown[1].1.starts_with("[workspace]"));
}

#[test]
fn acks_submissions_and_tree_locks_read_back() {
    let dir = Scratch::new("broker");
    dir.write("finished.log", "2026-01-01T00:00:00.000Z j-1 passed agent=abcdefgh123 ticket=-\n2026-01-01T00:00:00.000Z j-2 passed agent=zz ticket=-\n");
    assert_eq!(ack_agent(&dir.root(), "abcdefgh999", "", NOW).expect("ack"), ["j-1"]);
    assert!(ack_agent(&dir.root(), "abcdefgh999", "", NOW).expect("ack").is_empty());
    let theirs = node("const m = await import('./scripts/broker/finished-ack.mjs'); console.log(JSON.stringify([...m.readAcks(input)]));", &json!(dir.root()));
    assert_eq!(json!(read_acks(&dir.root()).into_iter().collect::<Vec<_>>()), theirs);
    dir.write("submissions.jsonl", "{\"id\":\"j-1\"}\n{\"id\":\"j-\n{\"id\":\"j-3\"}\n");
    assert_eq!(read_submissions(&dir.root()).len(), 2);
    dir.write("submitted/j-1.json", "{\"id\":\"j-1\"}");
    dir.write("submitted/j-2.json", "{\"id\":");
    assert!(submitted_job(&dir.root(), "j-1").is_some() && submitted_job(&dir.root(), "j-2").is_none());
    dir.write("broker/subtree/kit.lock", "{\"host\":\"another\",\"pid\":1,\"lane\":\"root\"}");
    assert!(live_tree_holder(&dir.root(), "kit").is_some());
    dir.write("broker/subtree/kit.lock", "{\"host\":");
    assert!(live_tree_holder(&dir.root(), "kit").is_none());
}
