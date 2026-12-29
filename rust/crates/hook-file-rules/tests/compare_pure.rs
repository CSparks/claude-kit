//! The reading functions against the JavaScript on the same inputs, and the files the Rust writes read back by the
//! JavaScript, in one node run over a fixture folder.

use std::process::Command;

use hook_core::testing::{TempDir, TEST_NOW_MS};
use hook_file_rules::broken_crates::{first_error, mark_broken, Failure, Markers, Writers};
use hook_file_rules::code_graph_families::families;
use hook_file_rules::crate_checks::{
    cargo_compiles, exit_covers_every_compile, outcome_failed, read_checks, record_check, was_killed, was_link_locked,
    CheckRecord,
};
use hook_file_rules::crate_folder_gate::{crate_folder_violation, list_of};
use hook_file_rules::doc_tree::{build_index, doc_link_targets, orphan_docs, purpose_of, Tree};
use hook_file_rules::message_file_owner::{message_file_problem, record_file_write};
use hook_file_rules::store_write_gate::store_write_violation;
use hook_file_rules::unreachable_source::is_unreachable_source;
use kit_base::jspath::{resolve, Style};
use kit_base::Env;
use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_store::checkout_holder::Holders;
use kit_store::turn_state::TurnStore;
use serde_json::{json, Value};

const LINES: &[&str] = &[
    "import a from 'x';", "  export * from \"./y\";", "const z = require( 'z' )", "export default class Q {",
    "export abstract interface I", "export const K = 1", "async function f() {}", "import os.path", "from . import x",
    "def g(a):", "class H(object):", "fn main() {", "pub struct S;", "pub(crate) fn hidden()", "import \"fmt\"",
    "func (r *R) M()", "type T struct", "#include \"a.h\"", "import java.util.List;", "public final class C",
    "enum E {", "\u{a0}\u{feff}def nbsp():", "\u{85}def next_line():", "defé x", "class Étude",
];

const OUTPUTS: &[&str] = &[
    "error[E0425]: cannot find value `x`\r\n --> src/lib.rs:1:15\r\n",
    "error: aborting due to 2 previous errors",
    "error:could not compile `a`",
    "src/a.rs:3:4: error: nope",
    "warning: unused\n  --> a.rs:1:1",
    "error: test failed, to rerun pass `-p a`",
    "process didn't exit successfully (exit code: 137)",
    "(exit status: 0xC000013A)", "exit=124", "exit=1240", "(signal: 9, SIGKILL)", "LINK : fatal error LNK1104",
    "os error 32", "os error 321", "test result: ok",
];

const COMMANDS: &[&str] = &[
    "cargo check", "cargo c -p a 2>&1 | tail -3", "A=1 B=\"2\" cargo +stable build", "timeout 165 cargo clippy -- -D warnings",
    "cargo test -p x --no-run", "cargo t name -- --nocapture", "cd w && cargo b && cargo test", "cargo check; echo done",
    "/usr/bin/cargo.exe check", "CARGO CHECK", "cargo --version", "cargo metadata", "echo \"cargo check\"", "",
    "cargo check 2>err.txt && cargo build",
];

const MARKDOWN: &[&str] = &[
    "# Title\n\nA **bold** [link](x.md) `code`.\n",
    "<!-- c -->\n[![badge](b)](u)\n---\n## Only a heading\n- item\n| cell |\n1. one\n",
    "```\nfenced prose\n```\r\nAfter the fence.\r\n",
    "[a](../up.md) [b](/root/dir/) [c](<sp.md>) [d](http://x) [e](//x) [f](#top) [g](%zz.md) [h](%C3%A9.md)\n[r]: ../ref.md \"t\"\n",
    "",
];

const MANIFESTS: &[&str] = &[
    "[workspace]\nmembers = [\"a/*\", './b/', \"c\\\\d\"]\nexclude = [\n # \"no\"\n \"e\" ]\n",
    "[package]\nmembers = [\"x\"]\n[workspace]\r\nresolver = \"2\"\r\n",
    "no workspace here",
];

fn same(label: &str, js: &Value, ours: Value, wrong: &mut Vec<String>) {
    if *js != ours {
        wrong.push(format!("{label}:\n  js   {js}\n  rust {ours}"));
    }
}

#[test]
fn the_rust_reads_and_writes_what_the_javascript_does() {
    let temp = TempDir::new("file-rules-pure");
    let at = |below: &str| resolve(Style::native(), &temp.path(below), &[]);
    let put = |below: &str, text: &str| {
        temp.write(below, text);
        at(below)
    };
    let env = Env::from_process();

    // A doc tree whose folder names sort differently by code unit and by locale.
    put("docs-repo/README.md", "# T\nTrunk.\n");
    put("docs-repo/Cargo.toml", "[workspace]\n");
    for name in ["Zeta", "alpha", "a_b", "a-b", "ab", "A1", "a.c"] {
        put(&format!("docs-repo/crates/{name}/Cargo.toml"), "[package]\n");
        put(&format!("docs-repo/crates/{name}/README.md"), &format!("Crate {name}.\n"));
    }
    put("docs-repo/lib/core/x.rs", "");
    put("docs-repo/docs/README.md", "Docs.\n");
    put("docs-repo/docs/tool.py", "");
    put("docs-repo/orphan.md", "# O\n");

    put("ws/Cargo.toml", "[workspace]\nmembers = [\"m/*\", \"deep/**\", \"one?\"]\nexclude = [\"m/out\"]\n");
    let new_files: Vec<String> =
        ["ws/m/a/src/lib.rs", "ws/m/a/Cargo.toml", "ws/m/out/x.rs", "ws/deep/x/y/z.rs", "ws/one1/a", "ws/other/a", "ws/top.rs"]
            .map(at)
            .to_vec();

    put(".ai/config.yml", "roadmap_mode: generated\n");
    let ticket = put(".ai/tickets/T-1.md", "---\nid: T-1\nstatus: todo\n---\n\n## Notes\nprose\n\n## History\n- x\n");
    let store_files = vec![
        ticket,
        put(".ai/decisions/D-1.md", "d"),
        put(".ai/tickets/README.md", "r"),
        at(".ai/tickets/new.md"),
        at(".ai/reminders/new.md"),
        at(".ai/ROADMAP.md"),
        at(".ai/tickets/INDEX.md"),
        at(".ai/loose.md"),
        put("projects/p/config.yml", "x"),
        at("projects/p/notes/n.md"),
    ];
    let edits = vec![
        json!({ "old_string": "status: todo" }),
        json!({ "old_string": "prose" }),
        json!({ "old_string": "- x" }),
        json!({ "old_string": "id: T-1" }),
        json!({ "content": "whole" }),
    ];

    put("k/Cargo.toml", "[package]\nname = \"k\"\n");
    put("k/src/lib.rs", "mod a;\nfn f() { let _ = r#\"mod raw;\"#; let c = '{'; }\n");
    put("k/src/a.rs", "mod b;\n");
    let sources: Vec<String> = ["k/src/lib.rs", "k/src/a.rs", "k/src/a/b.rs", "k/src/raw.rs", "k/src/c.rs", "k/benches/x.rs"]
        .map(at)
        .to_vec();

    // What the Rust writes and the JavaScript reads.
    let turns = TurnStore { dir: at("turns"), uid: None, dry_run: false };
    let tree = at("tree");
    put("tree/c/Cargo.toml", "[package]\nname = \"c\"\n");
    let file = put("tree/c/src/lib.rs", "x");
    turns.append_record(&tree, "toolwrites", &json!({ "w": "s|a", "p": "c/src/lib.rs", "ts": 1 }));
    let markers = Markers { dir: at("slots/broken-crates") };
    let holders = Holders { dir: at("holders") };
    let (files, trees) = ([file.clone()], [tree.clone()]);
    let failure = Failure {
        output: OUTPUTS[0],
        files: &files,
        crates: &[],
        scope: &[],
        checker: Some("s|b"),
        trees: &trees,
        tree_of: &|_| tree.clone(),
        now_ms: TEST_NOW_MS,
    };
    mark_broken(&markers, &failure, &Writers { turns: &turns, holders: &holders, env: &env });
    let record = CheckRecord {
        writer: "s|a".into(),
        ts: 7,
        ok: false,
        scope: vec![at("tree/c")],
        failed: Some(vec!["C:\\X\\Y".into()]),
        unfinished: true,
        theirs: false,
        unproven: false,
        from: None,
    };
    record_check(&turns, &tree, &record, &env);
    let message = put("msg.txt", "mine");
    record_file_write(&turns, &message, &content_hash_of("", &message), "s|a", &tree);

    let input = json!({
        "lines": LINES, "outputs": OUTPUTS, "commands": COMMANDS, "markdown": MARKDOWN, "manifests": MANIFESTS,
        "docRoot": at("docs-repo"), "newFiles": new_files, "storeFiles": store_files, "edits": edits, "sources": sources,
        "slots": at("slots"), "turns": turns.dir, "now": TEST_NOW_MS, "tree": tree, "message": message,
    });
    let input_file = put("input.json", &input.to_string());
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/compare_pure.mjs");
    let kit = resolve(Style::native(), concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."), &[]);
    let run = Command::new("node").args([script, &kit, &input_file]).output().expect("node runs");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let js: Value = serde_json::from_slice(&run.stdout).unwrap();
    let mut wrong = Vec::new();

    for (i, line) in LINES.iter().enumerate() {
        let ours: Vec<Value> = families()
            .iter()
            .map(|f| {
                let first = |re: &regex::Regex| re.captures(line).map(|c| c[1].to_string());
                let imports: Vec<String> = f.imports.iter().filter_map(first).collect();
                let defs: Vec<Value> = f.defs.iter().filter_map(|(re, kind)| first(re).map(|s| json!([s, kind]))).collect();
                json!({ "imports": imports, "defs": defs })
            })
            .collect();
        same(&format!("families {line:?}"), &js["families"][i], json!(ours), &mut wrong);
    }
    for (i, text) in OUTPUTS.iter().enumerate() {
        let ours = json!({
            "firstError": first_error(text), "failed": outcome_failed(text, false),
            "compileFailed": outcome_failed(text, true), "killed": was_killed(text), "locked": was_link_locked(text),
        });
        same(&format!("output {text:?}"), &js["outputs"][i], ours, &mut wrong);
    }
    for (i, command) in COMMANDS.iter().enumerate() {
        let compiles: Vec<Value> = cargo_compiles(command).iter().map(|c| json!([c.args, c.compile_only, c.at])).collect();
        let ours = json!({
            "compiles": compiles, "covers": exit_covers_every_compile(command, false),
            "piped": exit_covers_every_compile(command, true),
        });
        same(&format!("command {command:?}"), &js["commands"][i], ours, &mut wrong);
    }
    for (i, text) in MARKDOWN.iter().enumerate() {
        same(&format!("purpose {text:?}"), &js["purposes"][i], json!(purpose_of(text)), &mut wrong);
        same(&format!("links {text:?}"), &js["links"][i], json!(doc_link_targets("a/b/README.md", text)), &mut wrong);
    }
    let docs = at("docs-repo");
    let walked = Tree::walk(&docs);
    same("index", &js["index"], json!(build_index(&docs, &walked)), &mut wrong);
    same("orphans", &js["orphans"], json!(orphan_docs(&docs, &walked)), &mut wrong);
    for (i, text) in MANIFESTS.iter().enumerate() {
        same("lists", &js["lists"][i], json!([list_of(text, "members"), list_of(text, "exclude")]), &mut wrong);
    }
    for (i, file) in new_files.iter().enumerate() {
        let ours = crate_folder_violation(file, false, &tree).map(|v| json!([v.dir.replace('\\', "/"), v.rel, v.member]));
        same(&format!("folder {file}"), &js["folders"][i], json!(ours), &mut wrong);
    }
    let mut row = 0;
    for file in &store_files {
        for edit in &edits {
            let exists = std::path::Path::new(file).exists();
            let ours = store_write_violation(file, exists, Some(edit)).map(|v| {
                let exact = v.exact.map(|e| json!({ "part": e.part, "command": e.command }));
                json!([v.rel, v.command, v.why, exact])
            });
            same(&format!("store {file} {edit}"), &js["store"][row], json!(ours), &mut wrong);
            row += 1;
        }
    }
    for (i, file) in sources.iter().enumerate() {
        same(&format!("unreachable {file}"), &js["unreachable"][i], json!(is_unreachable_source(file)), &mut wrong);
    }
    let read = markers.read(TEST_NOW_MS);
    assert_eq!(read.len(), 1);
    let m = &read[0];
    let marker = json!([{
        "crate": m.crate_dir, "tree": m.tree, "error": m.error, "writer": m.writer, "label": m.label, "since": m.since,
        "checkedAt": m.checked_at, "checker": m.checker, "told": m.told, "file": m.file, "hash": m.hash,
    }]);
    same("marker", &js["markers"], marker, &mut wrong);
    let kept: Vec<Value> = read_checks(&turns, &tree, &env)
        .iter()
        .map(|c| json!({ "w": c.writer, "ts": c.ts, "ok": c.ok, "scope": c.scope, "failed": c.failed, "unfinished": c.unfinished }))
        .collect();
    same("checks", &js["checks"], json!(kept), &mut wrong);
    let ours = message_file_problem(&turns, &message, "s|other", "FOOTER", &tree);
    assert!(!ours.is_empty());
    same("message", &js["message"], json!(ours), &mut wrong);

    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
