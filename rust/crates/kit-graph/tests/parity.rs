//! The same lines through `scripts/code-graph.mjs` and through this library: the same output, error text and exit code.
//! `a_real_project_is_read_the_same` asks both about the checkout `KIT_PARITY_CWD` names and changes nothing.

use std::process::Command;

use hook_core::testing::TempDir;
use kit_base::Env;
use kit_store::command::{Answer, Call};
use serde_json::Value;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const SHOWN: usize = 12;
const NODE_CRASH: &str = "Assertion failed: !(handle->flags & UV_HANDLE_CLOSING)";

fn node(line: &[&str], cwd: &str) -> Answer {
    let done = Command::new("node").arg(format!("{KIT}/scripts/code-graph.mjs")).args(line).current_dir(cwd).output().expect("node starts");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).replace("\r\n", "\n");
    Answer { stdout: text(&done.stdout), stderr: text(&done.stderr), code: done.status.code().unwrap_or(-1) }
}

fn rust(line: &[&str], cwd: &str) -> Answer {
    let words = line.iter().map(|word| (*word).to_string()).collect();
    kit_graph::run(&Call::new(words, cwd.to_string(), Env::from_process(), KIT.to_string(), 0)).expect("it answers every line")
}

/// The entries of one list that the other does not have.
fn only(name: &str, one: &Value, other: &Value) -> Vec<String> {
    let [mine, theirs] = [one, other].map(|side| side[name].as_array().cloned().unwrap_or_default());
    let held: std::collections::HashSet<String> = theirs.iter().map(Value::to_string).collect();
    mine.iter().map(Value::to_string).filter(|entry| !held.contains(entry)).collect()
}

/// Where two answers part, "" when they are the same. Two graphs are told apart by their files and edges.
fn told_apart(node: &Answer, rust: &Answer) -> String {
    if node == rust {
        return String::new();
    }
    let graphs = [node, rust].map(|answer| serde_json::from_str::<Value>(&answer.stdout).ok().filter(|graph| graph["edges"].is_array()));
    let [Some(old), Some(new)] = graphs else { return format!("node: {node:?}\nrust: {rust:?}\n") };
    let mut told = format!("codes {} {}, errors {:?} {:?}\n", node.code, rust.code, node.stderr, rust.stderr);
    for name in ["files", "edges"] {
        for (side, entries) in [("node", only(name, &old, &new)), ("rust", only(name, &new, &old))] {
            let shown: String = entries.iter().take(SHOWN).map(|entry| format!("  {}\n", entry.chars().take(600).collect::<String>())).collect();
            told += &format!("{name} only {side} has: {}\n{shown}", entries.len());
        }
    }
    told
}

/// `process.exit` while the parsers are still loaded can end Node on Windows in an assertion of its own, after everything was
/// written. The exit code is lost then, and a line more is on the error output.
fn without_crash(told: Answer, meant: i32) -> Answer {
    match told.stderr.find(NODE_CRASH) {
        Some(at) => Answer { stderr: told.stderr[..at].to_string(), code: meant, ..told },
        None => told,
    }
}

fn compare(cwd: &str, lines: &[&[&str]]) -> usize {
    let mut differing = 0;
    for line in lines {
        let new = rust(line, cwd);
        let told = told_apart(&without_crash(node(line, cwd), new.code), &new);
        if !told.is_empty() {
            differing += 1;
            println!("--- {line:?}\n{told}");
        }
    }
    differing
}

fn git(dir: &TempDir, args: &[&str]) {
    let done = Command::new("git").args(["-c", "core.autocrlf=false", "-c", "user.name=a", "-c", "user.email=a@b"]).args(args).current_dir(dir.path(".")).output();
    assert!(done.expect("git starts").status.success(), "{args:?}");
}

/// A repo with two apps, a legacy folder, two crates and files of the languages read by pattern.
fn project() -> TempDir {
    let dir = TempDir::new("graph");
    for (path, text) in [
        (".ai/config.yml", "ids:\n  key: \"GRA\"\nlegacy_dir: old\n"),
        ("package.json", "{ \"name\": \"two\" }\n"),
        ("web/index.html", "<script type=\"module\" src=\"./main.tsx\"></script>\n"),
        ("web/main.tsx", "import { App } from './App';\nimport React from 'react';\nimport './style.css';\ncreateRoot(document.body).render(<App />);\n"),
        ("web/App.tsx", "import type { Shape } from './shape';\nexport function App() { return <div>{twice(1)}</div>; }\nfunction twice(n: number) { return n * 2; }\nexport default App;\n"),
        ("web/shape.ts", "export interface Shape { a: number }\nexport type Name = string;\nexport enum Kind { A, B }\nexport const LIMIT = 3, OTHER = 4;\nexport { twice as again } from './util/index';\n"),
        ("web/util/index.ts", "export * from './more';\nexport const twice = (n: number) => n * 2;\nexport class Box { open() {} }\n"),
        ("web/util/more.js", "const other = require('../shape');\nmodule.exports = { other };\nasync function late() { await import('./lazy.mjs'); }\n"),
        ("web/util/lazy.mjs", "export let a = 1;\nexport async function* walk() {}\n"),
        ("web/style.css", "body { }\n"),
        ("page/main.js", "import { twice } from '../web/util';\nReactDOM.render(twice(2), document.body);\n"),
        ("old/legacy.js", "export function twice(n) { return n; }\n"),
        ("tools/a.py", "import os\nfrom . import b\nfrom tools.b import run\n\nclass Tool:\n    def go(self):\n        pass\n\ndef main():\n    run()\n"),
        ("tools/b.py", "def run():\n    pass\nLIMIT = 3\n"),
        ("cmd/main.go", "package main\n\nimport (\n\t\"fmt\"\n\t\"two/inner\"\n)\n\ntype Shop struct{}\n\nfunc (s Shop) Open() {}\n\nfunc main() { fmt.Println(inner.Till()) }\n"),
        ("inner/till.go", "package inner\n\nconst Limit = 3\n\nfunc Till() int { return Limit }\n"),
        ("lib/a.rb", "require_relative 'b'\nclass Shop\n  def open; end\nend\n"),
        ("lib/b.rb", "module B\nend\n"),
        ("sim/a.zig", "const b = @import(\"b.zig\");\npub fn run() void {}\n"),
        ("sim/b.zig", "pub const Limit = 3;\n"),
        ("Cargo.toml", "[workspace]\nmembers = [\"near\", \"far\"]\n\n[workspace.dependencies]\nfar-away = { path = \"far\" }\n"),
        ("near/Cargo.toml", "[package]\nname = \"near\"\n\n[dependencies]\nfar-away.workspace = true\nserde = \"1\"\n"),
        ("near/src/lib.rs", "//! Near.\nmod a;\n#[path = \"odd/name.rs\"]\nmod odd;\npub mod inline {\n    use super::a::Thing;\n    pub fn within(_: Thing) {}\n}\npub use a::Thing;\npub use far_away::deep::*;\nmacro_rules! m { () => {} }\n"),
        ("near/src/a.rs", "use crate::odd::Odd;\nuse far_away::{deep::Deep, Top as T};\nuse serde::Serialize;\nmod child;\npub struct Thing(pub Odd);\nimpl Thing { pub fn new(_: T, _: Deep) -> Self { todo!() } }\npub(crate) const LIMIT: u8 = 3;\nstatic S: u8 = 1;\n"),
        ("near/src/a/child.rs", "use super::{Thing, LIMIT};\nuse super::super::odd;\npub enum Kind { A }\npub trait Go { fn go(&self); }\npub type Name = String;\npub fn made() -> Kind { Kind::A }\n"),
        ("near/src/odd/name.rs", "pub struct Odd;\n"),
        ("near/tests/it.rs", "use near::Thing;\nmod common;\n#[test]\nfn it() {}\n"),
        ("near/tests/common/mod.rs", "pub fn help() {}\n"),
        ("far/Cargo.toml", "[package]\nname = \"far-away\"\n"),
        ("far/src/lib.rs", "pub mod deep;\npub struct Top;\npub use deep::Deep;\n"),
        ("far/src/deep.rs", "pub struct Deep;\npub union U { a: u8 }\n"),
        ("gone.ts", "export const gone = 1;\n"),
        ("node_modules/x/index.js", "export const x = 1;\n"),
        (".gitignore", "node_modules/\n"),
        ("MAP.md", "# Map\n\n- `web/App.tsx` the app\n- `web/nowhere.ts` is gone\n- `tools/a.py`\n"),
    ] {
        dir.write(path, text);
    }
    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "-A"]);
    std::fs::remove_file(dir.path("gone.ts")).expect("removed");
    dir
}

#[test]
fn a_project_is_read_as_the_javascript_reads_it() {
    let dir = project();
    let lines: &[&[&str]] = &[
        &[],
        &["--legacy"],
        &["status"],
        &["web"],
        &["web", "status"],
        &["nowhere"],
        &["--help"],
        &["--codemap-check", "MAP.md"],
        &["--codemap-check", "NOMAP.md"],
        &["--query", "importers-of", "web/App.tsx"],
        &["--query", "importers-of", "web/util/index.ts"],
        &["--query", "importers-of", "near/src/a.rs"],
        &["--query", "importers-of", "near/src/odd/name.rs"],
        &["--query", "importers-of", "far/src/deep.rs"],
        &["--query", "importers-of", "tools/b.py"],
        &["--query", "importers-of", "inner/till.go"],
        &["--query", "importers-of", "web/none.ts"],
        &["--query", "importers-of", "web"],
        &["--query", "importers-of"],
        &["--query", "defines", "twice"],
        &["--query", "defines", "Thing"],
        &["--query", "defines", "none"],
        &["--query", "references-of", "twice"],
        &["--query", "references-of", "Thing"],
        &["--query", "references-of", "run"],
        &["--query", "surface", "web/shape.ts"],
        &["--query", "surface", "web/util/more.js"],
        &["--query", "surface", "near/src/lib.rs"],
        &["--query", "surface", "near/src/a/child.rs"],
        &["--query", "surface", "cmd/main.go"],
        &["--query", "surface", "sim/a.zig"],
        &["--query", "surface", "tools/a.py"],
        &["--query", "surface", "lib/a.rb"],
        &["--query", "duplicate-defines", "twice"],
        &["--query", "duplicate-defines", "main"],
        &["--legacy", "--query", "duplicate-defines", "twice"],
        &["--query", "entry-points"],
        &["--query", "nothing", "x"],
    ];
    assert_eq!(compare(&dir.path("."), lines), 0, "the lines that differ are printed above");
    let code = |line: &[&str]| rust(line, &dir.path(".")).code;
    assert_eq!((code(&["--codemap-check", "MAP.md"]), code(&["--codemap-check", "NOMAP.md"]), code(&["--query", "nothing", "x"])), (1, 1, 2));
}

#[test]
fn a_folder_without_git_and_a_written_graph_are_the_same() {
    let dir = TempDir::new("plain");
    dir.write("a/one.ts", "import { two } from './two';\nexport const one = two;\n");
    dir.write("a/two.ts", "export const two = 2;\n");
    dir.write("a/target/x.ts", "export const x = 2;\n");
    assert_eq!(compare(&dir.path("a"), &[&[], &["status"], &["--query", "importers-of", "two.ts"]]), 0, "printed above");
    dir.write("empty/x.txt", "x\n");
    assert_eq!(compare(&dir.path("empty"), &[&[], &["status"], &["--query", "defines", "x"]]), 0, "printed above");
    let line = ["--out", "made/graph.json"];
    let made = || {
        let text = std::fs::read_to_string(dir.path("a/made/graph.json")).expect("written");
        std::fs::remove_dir_all(dir.path("a/made")).expect("removed");
        text
    };
    let told = node(&line, &dir.path("a"));
    let written = made();
    assert_eq!(rust(&line, &dir.path("a")), told);
    assert_eq!(made(), written);
}

/// `KIT_PARITY_CWD=<checkout> cargo test -p kit-graph --test parity -- --ignored --nocapture a_real_project_is_read_the_same`
#[test]
#[ignore = "reads the checkout KIT_PARITY_CWD names"]
fn a_real_project_is_read_the_same() {
    let cwd = std::env::var("KIT_PARITY_CWD").expect("KIT_PARITY_CWD names a checkout");
    let lines: &[&[&str]] = &[
        &[],
        &["status"],
        &["--query", "entry-points"],
        &["--query", "defines", "main"],
        &["--query", "references-of", "new"],
        &["--query", "duplicate-defines", "main"],
    ];
    let differing = compare(&cwd, lines);
    println!("{} lines, {differing} differ", lines.len());
    assert_eq!(differing, 0, "printed above");
}
