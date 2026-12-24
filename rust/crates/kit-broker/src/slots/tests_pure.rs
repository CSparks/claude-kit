//! The pure functions, compared with the JavaScript on the same inputs.

use serde_json::{json, Value};

use super::broker_wait_state::{digest, has_job_id, job_id, never_started, wait_slot};
use super::build_inputs::targets_of;
use super::cargo_build_kinds::{built_kinds, ALL_KINDS};
use super::cargo_scope_dirs::{in_scope, scope_of, scope_via, selection};
use super::collapse_repeats::{collapse_repeats, normalize_key, MIN_RUN};
use super::iso_time::{date_parse, iso_string};
use super::sha1_hex::sha1_hex;
use super::tests_support::{node, strings};

#[test]
fn command_lines_read_as_the_javascript_reads_them() {
    let commands: Vec<Vec<&str>> = vec![
        vec!["build"],
        vec!["test", "-p", "a"],
        vec!["test", "--lib", "--test=x", "--", "--all-targets"],
        vec!["+nightly", "check", "--all-targets"],
        vec!["run", "--bin", "z", "--package=q@1.0", "-p=r", "--workspace"],
        vec!["test", "constructor"],
        vec!["bench"],
        vec!["clippy", "-p"],
        vec![],
    ];
    let theirs = node(
        "const k = await import('./scripts/broker/cargo-build-kinds.mjs'); const s = await import('./scripts/broker/cargo-scope-dirs.mjs');\n\
         console.log(JSON.stringify(input.map((a) => ({ kinds: k.ALL_KINDS.map((n) => k.builtKinds(a).has(n)), sel: s.selection(a) }))));",
        &json!(commands),
    );
    for (i, command) in commands.iter().enumerate() {
        let args = strings(command);
        let kinds = built_kinds(&args);
        let picked = selection(&args);
        let mine = json!({
            "kinds": ALL_KINDS.iter().map(|k| kinds.has(k)).collect::<Vec<_>>(),
            "sel": { "names": picked.names, "workspace": picked.workspace },
        });
        assert_eq!(mine, theirs[i], "{command:?}");
    }
}

#[test]
fn output_lines_fold_as_the_javascript_folds_them() {
    let inputs: Vec<Vec<&str>> = vec![
        vec!["   Compiling a v1", "   Compiling b v1", "   Compiling error-chain v0.12", "done"],
        vec!["step 1 of 9 0xAF", "step 2 of 9 0x12", "step 3.5 of 9 0x1", "x", "x", ""],
        vec!["error: boom", "error: boom", "error: boom", "thread 'main' panicked at x", "a FAILED", "a FAILED", "a FAILED"],
        vec!["queued, position 3", "queued, position 3", "queued, position 3"],
    ];
    let theirs = node(
        "const m = await import('./scripts/broker/collapse-repeats.mjs');\n\
         console.log(JSON.stringify(input.map((l) => ({ out: m.collapseRepeats(l), keys: l.map(m.normalizeKey) }))));",
        &json!(inputs),
    );
    for (i, lines) in inputs.iter().enumerate() {
        let mine = json!({ "out": collapse_repeats(lines, MIN_RUN), "keys": lines.iter().map(|l| normalize_key(l)).collect::<Vec<_>>() });
        assert_eq!(mine, theirs[i], "{lines:?}");
    }
}

#[test]
fn wait_state_answers_as_the_javascript_answers() {
    let texts = [
        "node submit.mjs --x",
        "a|b agent 𝄞 é",
        "j-abc-12",
        "'j-abc-12'",
        "xj-abc-12",
        "queued j-m1-z9 ok",
        "Error: cannot find MODULE x",
        "THE SYSTEM CANNOT FIND THE PATH",
        "",
        "0123456789012345678901234567890123456789012345678901234567890123456789",
    ];
    let theirs = node(
        "const m = await import('./hooks/lib/broker-wait-state.mjs');\n\
         console.log(JSON.stringify(input.map((t) => [m.waitSlot(t), m.jobId({ words: t.split(' ') }), m.digest(t), m.neverStarted(t), m.hasJobId(t)])));",
        &json!(texts),
    );
    for (i, text) in texts.iter().enumerate() {
        let words: Vec<&str> = text.split(' ').collect();
        let mine = json!([wait_slot(text), job_id(&words), digest(text), never_started(text), has_job_id(text)]);
        assert_eq!(mine, theirs[i], "{text:?}");
    }
    assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
}

#[test]
fn stamps_read_and_print_as_the_javascript_does() {
    let stamps = ["2026-12-24T17:39:31.000Z", "2024-02-29T23:59:59.9Z", "1969-12-31T00:00Z", "2026-03-01T10:00:00+02:30", "nonsense", ""];
    let theirs = node("console.log(JSON.stringify(input.map((t) => { const n = Date.parse(t); return [n, n === n ? new Date(n).toISOString() : '']; })));", &json!(stamps));
    for (i, stamp) in stamps.iter().enumerate() {
        let ms = date_parse(stamp);
        assert_eq!(json!([ms, ms.map(iso_string).unwrap_or_default()]), theirs[i], "{stamp:?}");
    }
}

#[test]
fn include_targets_resolve_beside_the_file_that_names_them() {
    let out = "src/a/lib.rs:3:include!(\"../gen/x.in\");\nsrc/b.rs:1:  include! ( \"y.inc\" ) include!(\"y.inc\")\nsrc/c.rs:9:include_str!(\"d.txt\")\nsrc/d.rs:2:include!(\"e.rs\");\r\nnot a hit";
    assert_eq!(targets_of(out), ["src/gen/x.in", "src/y.inc"]);
}

fn metadata(root: &str) -> Value {
    let at = |p: &str| kit_base::jspath::join(kit_base::jspath::Style::native(), &[root, p]);
    let pkg = |name: &str, targets: Value, source: Value| json!({ "id": format!("{name}-id"), "name": name, "source": source, "manifest_path": at(&format!("{name}/Cargo.toml")), "targets": targets });
    let target = |kind: &str, path: &str| json!({ "kind": [kind], "src_path": at(path) });
    json!({
        "workspace_root": root,
        "target_directory": at("target"),
        "workspace_members": ["a-id", "c-id"],
        "workspace_default_members": ["c-id"],
        "packages": [
            pkg("a", json!([target("lib", "a/src/lib.rs"), target("test", "a/tests/t.rs"), target("example", "a/examples/e.rs"), target("bin", "a/src/main.rs")]), Value::Null),
            pkg("b", json!([target("lib", "b/src/lib.rs"), target("custom-build", "b/build.rs"), target("test", "b/tests/t.rs")]), Value::Null),
            pkg("c", json!([target("lib", "c/lib.rs")]), Value::Null),
            pkg("d", json!([target("lib", "d/src/lib.rs")]), Value::Null),
            pkg("r", json!([target("lib", "r/src/lib.rs")]), json!("registry+x")),
        ],
        "resolve": { "nodes": [
            { "id": "a-id", "deps": [{ "pkg": "b-id", "dep_kinds": [{ "kind": null }] }, { "pkg": "d-id", "dep_kinds": [{ "kind": "dev" }] }, { "pkg": "r-id", "dep_kinds": [] }] },
            { "id": "b-id", "deps": [{ "pkg": "c-id", "dep_kinds": [{ "kind": "dev" }] }] },
        ] },
    })
}

#[test]
fn a_metadata_document_gives_the_javascript_scope() {
    let root = kit_base::jspath::resolve(kit_base::jspath::Style::native(), env!("CARGO_MANIFEST_DIR"), &["fixture ws"]);
    let inside = |p: &str| kit_base::jspath::join(kit_base::jspath::Style::native(), &[&root, p]);
    let cases: Vec<(Vec<&str>, String)> = vec![
        (vec!["build"], inside("a")),
        (vec!["test", "-p", "a"], root.clone()),
        (vec!["check", "-p", "b"], root.clone()),
        (vec!["build", "-p", "nope"], root.clone()),
        (vec!["build"], root.clone()),
        (vec!["test", "--workspace"], root.clone()),
    ];
    let files = [inside("a/src/x.rs"), inside("a/tests/t.rs"), inside("b/src/q.rs"), inside("b/tests/t.rs"), inside("d/src/lib.rs"), inside("Cargo.lock"), inside("elsewhere/y.rs")];
    let meta = metadata(&root);
    let theirs = node(
        "const s = await import('./scripts/broker/cargo-scope-dirs.mjs'); const k = await import('./scripts/broker/cargo-build-kinds.mjs');\n\
         console.log(JSON.stringify(input.cases.map(([args, cwd]) => { const r = s.scopeOf(input.meta, s.selection(args), cwd, k.builtKinds(args));\n\
         return { ...r, files: input.files.map((f) => [s.inScope(f, r.scope), s.scopeVia(f, r.via)]) }; })));",
        &json!({ "meta": meta, "files": files, "cases": cases }),
    );
    for (i, (command, cwd)) in cases.iter().enumerate() {
        let args = strings(command);
        let got = scope_of(&meta, &selection(&args), cwd, &built_kinds(&args)).expect("a metadata document");
        let held: Vec<&str> = got.scope.iter().map(String::as_str).collect();
        let via = Value::Object(got.via.clone());
        let mine = json!({
            "scope": got.scope, "via": got.via, "reason": got.reason, "crates": got.crates, "targetDir": got.target_dir,
            "files": files.iter().map(|f| json!([in_scope(f, &held), scope_via(f, Some(&via))])).collect::<Vec<_>>(),
        });
        assert_eq!(mine, theirs[i], "{command:?} in {cwd}");
    }
}
