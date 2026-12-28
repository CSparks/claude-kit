//! Every payload of the JavaScript tests run through both gates in one fixture: the same refusals and passes, the same
//! text to the byte and the same search-log rows, the listed differences (parity/differences.json) aside.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::process::Command;

use hook_core::testing::{TempDir, TestCall};
use hook_query_gate::JUDGE as CHECK;
use kit_base::jspath::{self, Style};
use serde_json::{json, Value};

/// What the gate and the programs it starts need of the machine.
const INHERITED: &[&str] = &["PATH", "PATHEXT", "SystemRoot", "SystemDrive", "windir", "ComSpec"];
const SHOWN_DIFFERENCES: usize = 8;
/// A part of each refusal text: a run that reaches none of one of these has compared nothing of it.
const HEADLINES: &[&str] = &[
    "searching the .ai work store",
    "grepping dependency sources",
    "the code index answers this exactly",
    "grepping the source tree to discover code",
    "grepping the committed source",
    "a search of every file a shell loop ranges over",
    "searching a set of source files through a pipe",
    "a line-range read of a named file",
    "a line read of a named log",
    "a pattern search of a named file",
    "a search command cannot be judged",
];
/// The files the cases name, so each takes the branch its JavaScript test meant.
const REPO_FILES: &[&str] = &[
    ".ai/SESSION.md", ".ai/config.yml", ".ai/tickets/KIT-T001.md", ".ai/decisions/KIT-D001.md", "crates/a/src/lib.rs",
    "crates/x/src/lib.rs", "crates/x/src/main.rs", "crates/rdg-world/src/lib.rs", "src/lib.rs", "src/main.rs", "src/main.ts",
    "src/a.cpp", "src/b.h", "src/a.ts", "src/t.cpp", "src/notes.cpp", "src/App.ts", "docs/guide.md", "docs/a.md", "docs/b.md",
    "Cargo.toml", "Makefile", "immortal-shop/Dockerfile", "assets/shaders/road.wgsl", "target/t.txt", "target/out.txt",
    "target/build.log", "target/t1.txt",
];

fn kit_root() -> String {
    jspath::normalize(Style::native(), &format!("{}/../../..", env!("CARGO_MANIFEST_DIR")))
}

struct Fixture {
    _temp: TempDir,
    base: String,
    folders: BTreeMap<&'static str, String>,
    env: BTreeMap<String, String>,
}

fn write(path: &str, text: &str) {
    fs::create_dir_all(jspath::dirname(Style::native(), path)).expect("folder");
    fs::write(path, text).expect("file");
}

fn git(dir: &str, args: &[&str]) {
    let done = Command::new("git").args(args).current_dir(dir).status().expect("git");
    assert!(done.success(), "git {args:?}");
}

fn fixture() -> Fixture {
    let temp = TempDir::new("query-gate");
    let base = jspath::realpath(&temp.path("")).expect("real temp path");
    let at = |below: &str| jspath::join(Style::native(), &[&base, below]);
    let folders: BTreeMap<&'static str, String> =
        ["repo", "other", "unadopted", "ignored", "scratch", "registered", "holder"].map(|name| (name, at(name))).into();
    for name in ["repo", "other", "unadopted", "ignored"] {
        fs::create_dir_all(&folders[name]).expect("repo folder");
        git(&folders[name], &["init", "-q"]);
    }
    for folder in [
        "repo/immortal-shop/pkg.v1", "repo/target/logs", "repo/target/broker", "other/.ai", "other/src", "ignored/.ai",
        "ignored/docs/generated", "scratch/plans", "scratch/.ai", "registered/src", "holder/proj/src",
    ] {
        fs::create_dir_all(at(folder)).expect("folder");
    }
    for file in REPO_FILES {
        write(&at(&format!("repo/{file}")), "a line\n");
    }
    write(&at("repo/.gitignore"), "target/\n");
    // A revision for `git grep <pattern> HEAD` to name.
    git(&folders["repo"], &["-c", "user.name=t", "-c", "user.email=t@t.invalid", "commit", "-q", "--allow-empty", "--no-verify", "-m", "x"]);
    write(&at("other/notes/log"), "x\n");
    write(&at("ignored/.claude-kit-ignore.yaml"), "one-file-search:\n  - docs/generated/**\n");
    write(&at("scratch/run.log"), "Town: 1\n");
    write(&at("scratch/u9.txt"), "plan's uv\n");
    write(&at("scratch/u9"), "plan's uv\n");
    write(&at("scratch/plans/a.md"), "plan\n");
    let registry = json!({ "projects": { "other": folders["registered"], "nested": at("holder/proj") } });
    write(&at("registry.json"), &registry.to_string());

    let mut env: BTreeMap<String, String> =
        INHERITED.iter().filter_map(|name| std::env::var(name).ok().map(|value| (name.to_string(), value))).collect();
    for (name, place) in [("HOME", "home"), ("USERPROFILE", "home"), ("TEMP", "tmp"), ("TMP", "tmp"), ("TMPDIR", "tmp")] {
        fs::create_dir_all(at(place)).expect("folder");
        env.insert(name.to_string(), at(place));
    }
    env.insert("CLAUDE_KIT_REGISTRY".into(), at("registry.json"));
    Fixture { _temp: temp, base, folders, env }
}

impl Fixture {
    fn log_dir(&self, side: &str) -> String {
        jspath::join(Style::native(), &[&self.base, &format!("log-{side}")])
    }

    /// The search-log rows one side wrote, sorted and without their times.
    fn logged(&self, side: &str) -> Vec<String> {
        let mut rows = Vec::new();
        for entry in fs::read_dir(self.log_dir(side)).expect("a search log").flatten() {
            for line in fs::read_to_string(entry.path()).expect("log file").lines() {
                let mut row: serde_json::Map<String, Value> = serde_json::from_str(line).expect("log row");
                assert!(row.shift_remove("ts").is_some(), "a row without its time");
                rows.push(Value::Object(row).to_string());
            }
        }
        rows.sort();
        rows
    }

    fn javascript(&self) -> Vec<Value> {
        let out = jspath::join(Style::native(), &[&self.base, "js.json"]);
        let setup = jspath::join(Style::native(), &[&self.base, "setup.json"]);
        let mut env = self.env.clone();
        env.insert("CLAUDE_KIT_SEARCH_LOG_DIR".into(), self.log_dir("js"));
        write(&setup, &json!({ "folders": self.folders, "env": env }).to_string());
        let script = format!("{}/tests/parity/run.mjs", env!("CARGO_MANIFEST_DIR"));
        let done = Command::new("node").args([script.as_str(), &setup, &out]).status().expect("node");
        assert!(done.success(), "the JavaScript run failed");
        serde_json::from_str(&fs::read_to_string(out).expect("results")).expect("rows")
    }

    /// The exit status and error text the Rust check ends a payload with, Err for a fault of the check.
    fn rust(&self, row: &Value) -> Result<(i64, String), String> {
        let cwd = row["cwd"].as_str().expect("cwd");
        let mut call = TestCall::new(row["payload"].clone()).cwd(cwd).kit_root(&kit_root());
        for (name, value) in &self.env {
            call = call.env(name, value);
        }
        match call.env("CLAUDE_KIT_SEARCH_LOG_DIR", &self.log_dir("rust")).run(CHECK) {
            Ok(answer) => Ok(answer.refusal.map_or((0, String::new()), |text| (2, text))),
            Err(fault) => Err(fault.to_string()),
        }
    }
}

fn first_line_apart(a: &str, b: &str) -> String {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split('\n').collect(), b.split('\n').collect());
    let at = (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i)).unwrap_or(0);
    format!("line {}:\n    js   {:?}\n    rust {:?}", at + 1, a.get(at), b.get(at))
}

fn listed() -> Vec<Value> {
    serde_json::from_str(include_str!("parity/differences.json")).expect("differences.json")
}

/// The entry of differences.json a row is, by its tool and command.
fn entry_of<'a>(listed: &'a [Value], row: &Value) -> Option<&'a Value> {
    let payload = &row["payload"];
    listed.iter().find(|d| d["tool"] == payload["tool_name"] && d["command"] == payload["tool_input"]["command"])
}

#[test]
fn every_payload_of_the_javascript_tests_ends_the_same() {
    let fixture = fixture();
    let rows = fixture.javascript();
    let listed = listed();
    let (mut apart, mut refusals, mut used) = (Vec::new(), Vec::new(), BTreeSet::new());
    let (mut js_alone, mut rust_alone) = (0, 0);
    for row in &rows {
        let (js_code, js_text) = (row["code"].as_i64().expect("code"), row["stderr"].as_str().expect("stderr"));
        let found = fixture.rust(row);
        if let Some(entry) = entry_of(&listed, row) {
            used.insert(entry["command"].as_str().expect("command"));
            js_alone += usize::from(entry["javascript"] == 2 && entry["rust"] == 0);
            rust_alone += usize::from(entry["javascript"] == 0 && entry["rust"] == 2);
            let ends = (Some(js_code), found.as_ref().ok().map(|f| f.0));
            // With `rust_says` both refuse, and only the Rust text holds it.
            let text_apart = entry["rust_says"].as_str().is_none_or(|says| {
                !js_text.contains(says) && found.as_ref().is_ok_and(|f| f.1.contains(says))
            });
            if ends != (entry["javascript"].as_i64(), entry["rust"].as_i64()) || !text_apart {
                let said = found.as_ref().map(|f| f.1.as_str()).unwrap_or_default();
                apart.push(format!("{}\n  listed as different, ended {ends:?}\n{}", row["payload"], first_line_apart(js_text, said)));
            }
            continue;
        }
        if js_code == 2 {
            refusals.push(js_text.to_string());
        }
        let why = match &found {
            // A fault passes the call; the JavaScript passes it too and says so on its error output.
            Err(fault) => (js_code != 0 || js_text.is_empty()).then(|| format!("Rust fault {fault}; JavaScript exit {js_code} {js_text:?}")),
            Ok((code, text)) if *code != js_code || (js_code == 2 && text != js_text) => {
                Some(format!("exit {js_code} / {code}; {}", first_line_apart(js_text, text)))
            }
            Ok(_) => (js_code == 0 && !js_text.is_empty()).then(|| format!("the JavaScript passed and said: {js_text:?}")),
        };
        apart.extend(why.map(|why| format!("{}\n  {why}", row["payload"])));
    }
    println!("{} payloads, {} refused by the JavaScript, {} apart", rows.len(), refusals.len(), apart.len());
    let shown: Vec<&String> = apart.iter().take(SHOWN_DIFFERENCES).collect();
    assert!(apart.is_empty(), "{} of {} apart:\n{shown:#?}", apart.len(), rows.len());
    assert_eq!(used.len(), listed.len(), "an entry of differences.json met no payload");
    let unreached: Vec<&&str> = HEADLINES.iter().filter(|h| !refusals.iter().any(|r| r.contains(**h))).collect();
    assert!(unreached.is_empty(), "no payload was refused with: {unreached:?}");
    // A listed payload one side alone refuses has its row in that side's log alone.
    let (mut js, mut rust) = (fixture.logged("js"), fixture.logged("rust"));
    js.retain(|row| match rust.iter().position(|r| r == row) {
        Some(at) => {
            rust.remove(at);
            false
        }
        None => true,
    });
    assert_eq!(rust.len(), rust_alone, "rows only the Rust wrote: {rust:#?}");
    assert_eq!(js.len(), js_alone, "rows only the JavaScript wrote: {js:#?}");
}
