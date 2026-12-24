//! Where the Rust is stricter than the JavaScript (`differences.json`): each entry measured both ways, beside the harmless
//! input of the same shape that still answers alike.

use std::path::Path;
use std::time::{Duration, SystemTime};

use kit_base::Env;
use serde_json::{json, Value};

use super::build_inputs::include_targets;
use super::build_slot_store::live_holds;
use super::build_write_hold::{build_hold_conflict, build_wait_command, HoldContext};
use super::cargo_build_kinds::{built_kinds, ALL_KINDS};
use super::git::git;
use super::tests_support::{kit_root, node, strings};
use super::write_window::{window_for, Place};
use crate::scratch::Scratch;

const LISTED: &str = include_str!("differences.json");

/// The entries of one function; a test of a difference nothing lists fails.
fn listed(function: &str) -> Vec<Value> {
    let entries: Vec<Value> = serde_json::from_str(LISTED).expect("the differences file is a JSON list");
    let found: Vec<Value> = entries.into_iter().filter(|e| e["function"] == function).collect();
    assert!(!found.is_empty(), "{function} has no entry");
    found
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).expect("clock").as_millis() as i64
}

fn age(path: &str, by: Duration) {
    let file = std::fs::File::options().write(true).open(path).expect("record");
    file.set_modified(SystemTime::now() - by).expect("mtime");
}

#[test]
fn a_name_a_shell_would_read_gets_no_command() {
    listed("buildWaitCommand");
    let env = Env::from_process();
    let root = kit_root();
    let tree = Scratch::new("quote");
    let cwd = tree.root();
    let never = |_: &str| false;
    let at = HoldContext { cwd: &cwd, env: &env, kit_root: &root, now_ms: now_ms(), unreachable: &never };
    let plain = tree.path("My Games (old)/src/l\u{e9}b_a-b.rs");
    let theirs = node(
        "const m = await import('./hooks/lib/build-write-hold.mjs'); console.log(JSON.stringify(m.buildWaitCommand(input, 'S|a-1')));",
        &json!(plain),
    );
    assert_eq!(Value::from(build_wait_command(&plain, "S|a-1", at)), theirs);
    for name in ["a$(x).rs", "a`x`.rs", "a\"b.rs", "a'b.rs", "a;b.rs", "a&b.rs"] {
        let said = build_wait_command(&tree.path(name), "S|a", at);
        assert!(!said.contains("builds --wait") && !said.contains(name), "{said}");
    }
    for writer in ["S|$(x)", "S|`x`", "S|a\"b"] {
        let said = build_wait_command(&plain, writer, at);
        assert!(!said.contains("builds --wait") && !said.contains(writer), "{said}");
    }
}

#[test]
fn a_fresh_unreadable_record_is_kept_and_held() {
    listed("liveHolds");
    listed("liveWindows");
    let slots = Scratch::new("torn");
    let tree = Scratch::new("torn-tree");
    let file = tree.write("src/lib.rs", "");
    let fresh = slots.write("slot-1", "{\"pid\":");
    let old = slots.write("slot-2", "{\"pid\":");
    age(&old, Duration::from_secs(60));
    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_BUILD_SLOT_DIR", &slots.root());
    let (cwd, root) = (tree.root(), kit_root());
    let never = |_: &str| false;
    let at = HoldContext { cwd: &cwd, env: &env, kit_root: &root, now_ms: now_ms(), unreachable: &never };
    assert!(build_hold_conflict(&file, "S|a", None, at).expect("holds").is_some());
    assert!(build_hold_conflict(&file, "", None, at).expect("holds").is_some());
    assert!(Path::new(&fresh).exists() && !Path::new(&old).exists());
    assert!(build_hold_conflict(&tree.path("notes.md"), "S|a", None, at).expect("holds").is_none());
    age(&fresh, Duration::from_secs(60));
    assert!(live_holds(&slots.root(), now_ms()).expect("holds").is_empty() && !Path::new(&fresh).exists());

    let window = slots.write("windows/w.json", "");
    let place = Place { cwd: &cwd, env: &env };
    assert!(window_for(&file, now_ms(), place).expect("windows").is_none());
    assert!(Path::new(&window).exists());
    age(&window, Duration::from_secs(60));
    window_for(&file, now_ms(), place).expect("windows");
    assert!(!Path::new(&window).exists());

    let theirs = Scratch::new("torn-js");
    theirs.write("slot-1", "{\"pid\":");
    node(
        "process.env.CLAUDE_KIT_BUILD_SLOT_DIR = input; const s = await import('./scripts/broker/build-slot-store.mjs'); console.log(JSON.stringify(s.liveHolds()));",
        &json!(theirs.root()),
    );
    assert!(!Path::new(&theirs.path("slot-1")).exists(), "the JavaScript no longer differs");
}

#[test]
fn a_prototype_word_is_not_a_flag() {
    let entry = &listed("builtKinds")[0];
    let commands = [entry["input"].clone(), json!(["test", "constructors"]), json!(["test", "--lib", "toString"])];
    let theirs = node(
        "const k = await import('./scripts/broker/cargo-build-kinds.mjs');\n\
         console.log(JSON.stringify(input.map((a) => k.ALL_KINDS.map((n) => k.builtKinds(a).has(n)))));",
        &json!(commands),
    );
    let mine: Vec<Value> = commands
        .iter()
        .map(|c| {
            let words: Vec<&str> = c.as_array().expect("words").iter().filter_map(Value::as_str).collect();
            let kinds = built_kinds(&strings(&words));
            json!(ALL_KINDS.iter().map(|k| kinds.has(k)).collect::<Vec<_>>())
        })
        .collect();
    assert_ne!(mine[0], theirs[0], "the JavaScript no longer differs");
    assert!(built_kinds(&strings(&["test", "constructor"])).has("test"));
    assert_eq!(mine[1], theirs[1]);
    assert_eq!(mine[2], theirs[2]);
}

#[test]
fn include_targets_of_a_crlf_source_are_found() {
    listed("includeTargets");
    let tree = Scratch::new("crlf");
    tree.write("src/a.rs", "include!(\"crlf.in\");\r\nfn a() {}\r\n");
    tree.write("src/b.rs", "include!(\"lf.in\");\n");
    let (root, env) = (tree.root(), Env::from_process());
    for args in [["init", "-q"].as_slice(), &["config", "core.autocrlf", "false"], &["add", "src"]] {
        assert_eq!(git(args, &root, &env).code, 0);
    }
    assert_eq!(include_targets(&root, &env), ["src/crlf.in", "src/lf.in"]);
    let theirs = node("const i = await import('./scripts/broker/build-inputs.mjs'); console.log(JSON.stringify(i.includeTargets(input)));", &json!(root));
    assert_eq!(theirs, json!(["src/lf.in"]), "the JavaScript no longer differs");
}
