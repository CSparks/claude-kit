//! The pure functions, against their JavaScript test cases and against node on the same inputs.

mod common;

use kit_base::jspath::{self, Style};
use kit_base::jstext::{number_text, to_json};
use kit_base::msys_path::msys_to_native;
use kit_base::{excluded_trees, hook_transcript, paths, runtime_path, subagent_id, time, Clock, Env};
use serde_json::{json, Value};

const TEMP: &str = r"C:\Users\x\AppData\Local\Temp";

#[test]
fn msys_paths_map_to_native_ones() {
    let win = |p| msys_to_native(p, true, TEMP);
    let posix = |p| msys_to_native(p, false, "/tmp");
    assert_eq!(win("/tmp/a/b.txt"), "C:/Users/x/AppData/Local/Temp/a/b.txt");
    assert_eq!(win("/tmp"), "C:/Users/x/AppData/Local/Temp");
    assert_eq!((win("/c/x/y"), posix("/d/x")), ("c:/x/y".into(), "d:/x".into()));
    for same in ["/tmpfoo/x", "/var/tmp/x", "C:/a/b", "a/b"] {
        assert_eq!(win(same), same);
    }
    assert_eq!(posix("/tmp/x"), "/tmp/x");
}

#[test]
fn path_functions_agree_with_node() {
    let singles = [
        "", ".", "..", "/", "//", r"\", "a", "a/b/", "a//b", "../a/../..", "/a/./b/..", "C:", r"C:\", "C:x", r"c:/a\b\", r"C:\a\..\..",
        r"\\server\share", r"\\server\share\a\..", "//server/share/x/", r"\a\b", "a/.git", "/tmp/é/x",
    ];
    let pairs = [
        ("/a/b", "c"), ("/a/b", "../c/"), ("/a", "/d"), (r"C:\a\b", "c"), (r"C:\a", r"\d"), (r"C:\a", "Q:x"), (r"C:\a", "C:x"),
        (r"C:\a", r"D:\y\"), ("", "a"), ("a", ""), (r"\\s\h\a", r"..\.."),
    ];
    let script = r#"
      import path from 'node:path';
      const styles = [path.win32, path.posix];
      console.log(JSON.stringify(styles.map((p, i) => ({
        one: input.singles.map((s) => [p.normalize(s), p.dirname(s), p.basename(s), p.isAbsolute(s)]),
        two: input.pairs.map(([a, b]) => [p.join(a, b), p.resolve(input.cwd[i], a, b)]),
      }))));
    "#;
    let cwd = [r"C:\work\dir", "/work/dir"];
    let theirs = common::node(script, &json!({ "singles": singles, "pairs": pairs, "cwd": cwd }));
    for (i, style) in [Style::Win32, Style::Posix].into_iter().enumerate() {
        for (n, s) in singles.iter().enumerate() {
            let ours = json!([jspath::normalize(style, s), jspath::dirname(style, s), jspath::basename(style, s), jspath::is_absolute(style, s)]);
            assert_eq!(ours, theirs[i]["one"][n], "{style:?} {s:?}");
        }
        for (n, (a, b)) in pairs.iter().enumerate() {
            let ours = json!([jspath::join(style, &[a, b]), jspath::resolve(style, cwd[i], &[a, b])]);
            assert_eq!(ours, theirs[i]["two"][n], "{style:?} {a:?} {b:?}");
        }
    }
}

#[test]
fn numbers_print_as_javascript_prints_them() {
    let numbers: Vec<f64> =
        vec![0.0, -0.0, 1.0, -1.5, 100.0, 1e20, 1e21, 1.5e300, 1e-6, 1e-7, -1.25e-9, 1735000000000.1235, 0.1, 123456.789, 5e-324];
    let theirs = common::node("console.log(JSON.stringify(input.map((n) => String(n))));", &json!(numbers));
    let ours: Vec<String> = numbers.iter().map(|&n| number_text(n)).collect();
    assert_eq!(theirs, json!(ours));
    assert_eq!(to_json(&json!({ "a": 2.0, "10": 1, "2": [1.5] })), r#"{"2":[1.5],"10":1,"a":2}"#);
}

#[test]
fn utc_days_agree_with_date_parse() {
    let dates = json!([
        "2026-12-24", "2026-12-24T23:59:59Z", "  2026-01-01  ", "2026-02-30", "2026-04-31", "2026-13-01", "2026-00-10", "2026-01-32",
        "2026-01-00", "2026", "2026-07", "", "soon", "1969-12-31",
    ]);
    let script = "import { utcDay } from './hooks/lib/time.mjs';\nconsole.log(JSON.stringify(input.map(utcDay)));";
    let theirs = common::node(script, &dates);
    let ours: Vec<Option<i64>> = dates.as_array().expect("list").iter().map(|d| time::utc_day(d.as_str().expect("text"))).collect();
    assert_eq!(theirs, json!(ours), "{dates}");
}

#[test]
fn the_date_is_the_local_one() {
    let late = Clock::fixed(1_798_156_800_000 - 1, 3600);
    assert_eq!(kit_base::local_date::local_date(late), "2026-12-25");
    assert_eq!(kit_base::local_date::local_date(Clock::fixed(late.now_ms, -3600)), "2026-12-24");
}

#[test]
fn path_classes_match_the_javascript() {
    let names = [
        "a/node_modules/b.js", "target/x", "/target/x", "x/.git/", "a/targets/b", "Cargo.lock", "go.sum", "package-lock.json",
        "a/pnpm-lock.yaml", "lock.txt", ".ai/x.md", "a/.ai/x", r"a\.ai\x", "a.ai/x", "a/B.TXT", ".gitignore", "a.b/c", "Makefile",
    ];
    let script = r#"
      import { VENDORED, LOCKFILES, isStorePath, fileExt } from './hooks/lib/paths.mjs';
      console.log(JSON.stringify(input.map((p) => [VENDORED.test(p), LOCKFILES.test(p), isStorePath(p), fileExt(p)])));
    "#;
    let theirs = common::node(script, &json!(names));
    for (n, p) in names.iter().enumerate() {
        let ours = json!([paths::is_vendored(p), paths::is_lockfile(p), paths::is_store_path(p), paths::file_ext(p)]);
        assert_eq!(ours, theirs[n], "{p}");
    }
}

#[test]
fn agents_and_their_transcripts_agree_with_the_javascript() {
    let payloads = json!([
        { "agent_id": " a1 ", "transcript_path": "/p/s.jsonl" },
        { "agentId": "a2" },
        { "agent_id": "  ", "transcript_path": r"C:\p\agent-Zz.JSONL" },
        { "agent_id": "a3", "transcript_path": "/p/s.JSONL" },
        { "transcript_path": "/p/s.jsonl" },
        {},
    ]);
    let script = r#"
      import { subagentId } from './hooks/lib/subagent-id.mjs';
      import { agentTranscript } from './hooks/lib/hook-transcript.mjs';
      console.log(JSON.stringify(input.map((p) => [subagentId(p), agentTranscript(p)])));
    "#;
    let theirs = common::node(script, &payloads);
    let ours: Vec<Value> = payloads
        .as_array()
        .expect("list")
        .iter()
        .map(|p| json!([subagent_id::subagent_id(p), hook_transcript::agent_transcript(p)]))
        .collect();
    assert_eq!(theirs, json!(ours));
}

#[test]
fn excluded_roots_hold_what_is_under_them() {
    let root = if cfg!(windows) { r"D:\fleet\the-commodore" } else { "/fleet/the-commodore" }.to_string();
    let registry = json!({ "excluded": [root, "  ", 7] });
    let roots = excluded_trees::excluded_roots(&registry);
    assert_eq!(roots, vec![root.clone()]);
    let hit = |p: &str| excluded_trees::excluded_root(p, &roots, &root).is_some();
    assert!(hit(&root) && hit(&format!("{root}/a/deep")) && hit("relative/inside"));
    assert!(!hit(&format!("{root}-two")) && !hit("") && !hit(&format!("{root}/..")));
    if cfg!(windows) {
        assert!(hit(&root.to_uppercase().replace('\\', "/")));
    }
    assert!(excluded_trees::excluded_among(&[None, Some(&root)], &roots, &root).is_some());
    let said = excluded_trees::refusal("cap", &root, &roots).expect("refused");
    assert!(said.starts_with("cap: claude-kit is off under "));
}

#[test]
fn published_copies_and_users_are_found_from_the_environment() {
    let env = Env::from_pairs([("CLAUDE_KIT_RUNTIME", "/r"), ("KIT_USER", "  ")]);
    assert!(runtime_path::is_sealed_runtime("/r/abcdef1/scripts", "/", &env));
    assert!(runtime_path::is_sealed_runtime("/r/current", "/", &env));
    assert!(!runtime_path::is_sealed_runtime("/r/currents", "/", &env));
    assert!(!runtime_path::is_sealed_runtime("/r/.verify-abcdef1", "/", &env));
    assert!(!runtime_path::is_sealed_runtime("/r", "/", &env));
    assert_eq!(kit_base::identity::resolve_user(&env, Some(" sam ")), "sam");
    assert_eq!(kit_base::identity::resolve_user(&env, None), "user");
}
