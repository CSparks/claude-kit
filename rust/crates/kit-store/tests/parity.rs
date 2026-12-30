//! The share-1 modules of kit-store against their JavaScript twins: one node process answers the same inputs, and the
//! files each side writes into its own fixture folder are compared byte for byte.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::checkout_holder::{Beat, Claim, Holders};
use kit_store::turn_state::TurnStore;
use kit_store::{block_triage, config, difficulty, exclusions, git_state, registry, reminders, session_identity, write_policy};
use serde_json::{json, Value};

const NOW: i64 = 1_800_000_000_000;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn put(path: &str, text: &str) {
    std::fs::create_dir_all(Path::new(path).parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Every file under `dir` by relative path, its bytes as text.
fn files(dir: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut pending = vec![String::new()];
    while let Some(rel) = pending.pop() {
        for entry in std::fs::read_dir(Path::new(dir).join(&rel)).unwrap().flatten() {
            let child = entry.file_name().to_string_lossy().into_owned();
            let name = if rel.is_empty() { child } else { format!("{rel}/{child}") };
            if entry.path().is_dir() {
                pending.push(name);
            } else {
                out.insert(name, std::fs::read_to_string(entry.path()).unwrap());
            }
        }
    }
    out
}

fn fixture_store(root: &str) {
    let config = "capture:\n  mode: \"warn\"\n  signals:\n    - 'fix\\b'\n    - \"add \\w+\"\nlegacy_dir: ./old/ # retired\nwatch_repos: [ '../a', \"b\" , //host/share ,]\nuat:\n  note: x\n  default: none\nwrite_policy:\n  forbidden:\n    - glob: \"**/*.ts\"\n      reason: 'RG-D022: no'\n    - glob: a?.js\n";
    put(&join(&[root, ".ai", "config.yml"]), config);
    put(&join(&[root, ".ai", "lineage.yml"]), "- name: 'engine'\r\n  role: base\r\n  url: \"http://x\"\r\n  other: y\r\n- name: b\r\n");
    put(&join(&[root, ".claude-kit-ignore.yaml"]), "# c\nmagic:\n  - 'src/**' # why\n\t- a.rs\n\"*\":\n  - b/**\n");
    put(&join(&[root, ".ai", "reminders", "REM-2-b.md"]), "---\nlast_done: 2026-01-01\nevery_days: 7d\ntitle: \"Two\"\n---\n");
    put(&join(&[root, ".ai", "reminders", "REM-1-a.md"]), "---\nid: REM-1\nlast_done: 2020-01-01\n---\n");
    put(&join(&[root, ".ai", "reminders", "off.md"]), "---\nid: REM-3\nenabled: no\nlast_done: 2020-01-01\n---\n");
    put(&join(&[root, ".ai", "reminders", "REM-4-later.md"]), "---\nid: REM-4\nlast_done: 2020-01-02\nsnooze_until: 9999-01-01\n---\n");
    put(&join(&[root, ".ai", "reminders", "REM-5-again.md"]), "---\nid: REM-5\nlast_done: 2020-01-02\nsnooze_until: 2020-02-01\n---\n");
}

struct Side {
    root: String,
    turns: String,
    holders: String,
    registry: String,
}

impl Side {
    fn new(base: &str, name: &str) -> Side {
        let dir = join(&[base, name]);
        let root = join(&[&dir, "repo"]);
        fixture_store(&root);
        Side { turns: join(&[&dir, "turns"]), holders: join(&[&dir, "holders"]), registry: join(&[&dir, "registry.json"]), root }
    }
}

fn parsed_json(d: Option<difficulty::Difficulty>) -> Value {
    let Some(d) = d else { return Value::Null };
    let fields: serde_json::Map<String, Value> = d.fields.iter().map(|(k, v)| (k.clone(), v.clone().into())).collect();
    let scores: serde_json::Map<String, Value> = d.scores.iter().map(|(k, v)| ((*k).to_string(), (*v).into())).collect();
    json!({ "tier": d.tier, "fields": fields, "scores": scores, "sum": d.sum, "impliedTier": d.implied_tier, "family": d.family, "problems": d.problems })
}

#[test]
fn share_one_agrees_with_the_javascript() {
    let base = join(&[&std::env::temp_dir().to_string_lossy(), &format!("kit-store-parity-{}", std::process::id())]);
    let (rust, js) = (Side::new(&base, "rust"), Side::new(&base, "js"));
    let tree = "D:/Some Repo\\x/";
    let tags = [
        "[difficulty: medium; systems=2 root=area proof=numeric ref=yes coupling=own context=m]",
        "[DIFFICULTY: Extreme ;systems=4 root=unknown proof=judgement ref=no coupling=global context=l; more]",
        "[difficulty: ; systems=1.5 root=x]",
        "[difficulty: very-hard; systems=0x3 root=known root=unknown proof=mixed ref=partial coupling=shared context=l]",
        "none",
    ];
    let prompt = "Parts:\r\n- one\r\n * two\nnot\n3. three";
    let globs = [("src/**/*.rs", "src/a.rs"), ("src/*", "src/a/b"), ("**", "a/b"), ("a.b", "axb"), ("./x?", "xy"), ("[a]{1}+", "[a]{1}+"), ("**/*.ts", "x/y/z.ts")];
    let rels = [("D:\\R\\", "d:/r/a/b"), ("/r", "./a"), ("", "/a"), ("D:/R", "E:/R/a")];
    let sources = [
        "a\n// claude-kit-ignore-start magic, x\nb\n# claude-kit-ignore-end\nc -- claude-kit-ignore magic\n",
        "// claude-kit-ignore-file all\r\n",
        "# claude-kit-ignore-line magic prose\nnext\n",
        "// claude-kit-ignore-start other\n// claude-kit-ignore magic\n",
    ];
    let probes = ["please FIX it", "fixture", "add thing", "default"];
    let topics = ["  Hello, World! ", "--a--", "ÉCOLE x"];
    let wip = json!({ "clean": false, "dirty": ["M a", "?? b"], "unpushed": ["x".repeat(150), "y"] });
    let state = json!({ "files": [{ "p": "a \"q\" é\u{2028}", "ts": 1.5 }], "n": 2, "10": 1, "2": null });
    let input = json!({
        "root": js.root, "tree": tree, "now": NOW, "tags": tags, "prompt": prompt, "globs": globs, "rels": rels,
        "sources": sources, "probes": probes, "topics": topics, "wip": wip, "state": state,
    });

    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("parity.mjs");
    let mut node = Command::new("node")
        .arg(script)
        .env("CLAUDE_KIT_TURN_STATE", &js.turns)
        .env("CLAUDE_KIT_HOLDERS_DIR", &js.holders)
        .env("CLAUDE_KIT_REGISTRY", &js.registry)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    node.stdin.take().unwrap().write_all(input.to_string().as_bytes()).unwrap();
    let output = node.wait_with_output().unwrap();
    assert!(output.status.success(), "the JavaScript side failed");
    let expected: Value = serde_json::from_slice(&output.stdout).unwrap();
    let same = |key: &str, got: Value| assert_eq!(got, expected[key], "{key}");

    same("parsed", tags.iter().map(|t| parsed_json(difficulty::parse_difficulty(t))).collect());
    same("accepted", json!(difficulty::accepted_value_lines()));
    same("bands", json!(difficulty::tier_bands()));
    same("split", tags.iter().map(|t| json!(difficulty::split_reason(difficulty::parse_difficulty(t).as_ref(), prompt))).collect());
    same("globs", globs.iter().map(|(g, p)| json!(exclusions::glob_to_regexp(g).unwrap().is_match(p))).collect());
    same("rels", rels.iter().map(|(r, f)| json!(exclusions::rel_for_glob(r, f))).collect());
    same("marks", sources.iter().map(|s| {
        let found = exclusions::marker_excluded_lines(s, "magic");
        json!([found.whole_file, found.lines])
    }).collect());
    same("ignore", json!(exclusions::load_ignore_config(&rust.root)));
    same("footer", json!(exclusions::exclude_footer("magic", "")));
    same("triage", json!([block_triage::TRIAGE_LINE, block_triage::TRIAGE_SHORT]));
    let capture = config::load_capture_config(&rust.root, &["default".to_string()]);
    let hits: Vec<Vec<bool>> = probes.iter().map(|p| capture.signals.iter().map(|s| s.is_match(p).unwrap()).collect()).collect();
    same("capture", json!([capture.enabled, capture.mode, hits]));
    same("legacy", json!(config::legacy_dir(&rust.root)));
    // The JavaScript's answer without the entries listed as deliberate differences.
    let differences: Vec<Value> = serde_json::from_str(include_str!("differences.json")).unwrap();
    let refused = |name: &Value| differences.iter().any(|d| d["function"] == "watchRepos" && &d["input"] == name);
    let watched: Vec<&Value> = expected["watch"].as_array().unwrap().iter().filter(|name| !refused(name)).collect();
    assert!(watched.len() < expected["watch"].as_array().unwrap().len(), "the listed difference is exercised");
    assert_eq!(json!(config::watch_repos(&rust.root)), json!(watched), "watch");
    same("lineage", config::read_lineage(&rust.root).iter().map(|l| json!({ "name": l.name, "role": l.role, "note": l.note, "url": l.url, "path": l.path })).collect());
    same("uat", json!(config::uat_default(&rust.root)));
    same("policy", write_policy::load_write_policy(&rust.root).iter().map(|e| json!({ "glob": e.glob, "reason": e.reason })).collect());
    same("topics", topics.iter().map(|t| json!(session_identity::normalize_topic(t))).collect());
    same("block", json!(session_identity::identity_block("t", "s")));
    let lines = |key: &str| wip[key].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
    same("wip", json!(git_state::format_wip("repo", 1, 1, &git_state::Wip { clean: false, dirty: lines("dirty"), unpushed: lines("unpushed"), unread: None })));
    let due = reminders::scan_reminders(&rust.root, kit_base::Clock::system().now_ms);
    assert_eq!(due.due.iter().map(|due| due.id.as_str()).collect::<Vec<_>>(), ["REM-1", "REM-5", "REM-2"], "neither the muted nor the snoozed one");
    let due_json:Vec<Value> = due.due.iter().map(|d| json!({ "id": d.id, "title": d.title, "overdueDays": d.overdue_days, "file": d.file })).collect();
    same("reminders", json!({ "due": due_json, "total": due.total }));

    let store = TurnStore { dir: rust.turns.clone(), uid: None, dry_run: false };
    store.write(tree, &state, "");
    store.write(tree, &state, "slot");
    store.append_record(tree, "rec", &state);
    store.append_record(tree, "rec", &state);
    same("slots", json!(store.slot_names(tree, "")));
    same("records", json!(store.read_records(tree, "rec")));
    same("readSlots", json!(store.read_slots(tree, "s")));
    assert_eq!(files(&rust.turns), files(&js.turns), "turn state files");

    let holders = Holders { dir: rust.holders.clone() };
    let who = Beat { tree, session: "sess:1", now_ms: NOW, ..Beat::default() };
    holders.beat(&Beat { label: "first", agent: "agent-aaaaaaaa", ..who });
    holders.refuse_edit(tree, "sess:1", "a.rs", NOW);
    holders.refuse_edit(tree, "sess:1", "b.rs", NOW);
    holders.note_legacy_claims(tree, "sess:1", &["z.rs".into(), "y.rs".into()], NOW);
    holders.beat(&Beat { origin: "D:/x", edited: "a.rs", now_ms: NOW + 5, ..who });
    for rel in ["one", "two", "one"] {
        holders.claim_file(&Claim { tree, session: "sess:1", agent: "agent-aaaaaaaa", rel, head: "abc", now_ms: NOW, label: "" });
    }
    let mut live = holders.live_holders(tree, NOW + 10, true).unwrap();
    live.iter_mut().for_each(|e| {
        e.shift_remove("file");
    });
    same("holders", json!(live));
    same("claimants", json!(holders.live_claimants(tree, NOW + 10, true).unwrap()));
    same("entries", holders.agent_entries("agent-aa").iter().map(|e| json!({ "agent": e.agent, "beatAt": e.beat_at, "kind": e.kind })).collect());
    assert_eq!(files(&rust.holders), files(&js.holders), "holder files");

    let env = Env::from_pairs([("CLAUDE_KIT_REGISTRY", rust.registry.as_str())]);
    let record = registry::Record { registry: &rust.registry, name: "alpha", repo_root: &rust.root, data_root: None, set_command: "set.mjs" };
    assert_eq!(registry::record_project(&record, &env), None);
    registry::record_unbounded(&rust.registry, "/u/.ai");
    // Each side records its own fixture repo, so the two differ in that one name.
    let repo_text = |side: &Side| Value::from(side.root.as_str()).to_string();
    let written = |side: &Side| std::fs::read_to_string(&side.registry).unwrap().replace(&repo_text(side), "\"REPO\"");
    assert_eq!(written(&rust), written(&js), "registry file");

    session_identity::write_identity(&join(&[&rust.root, ".ai"]), session_identity::Patch { session: Some("s1"), topic: Some("topic") }, NOW);
    let identity = |side: &Side| {
        let text = std::fs::read_to_string(join(&[&side.root, ".ai", ".session"])).unwrap();
        let at = text.find("\"updated\": \"").unwrap() + "\"updated\": \"".len();
        format!("{}{}", &text[..at], &text[at + "2026-12-24T00:00:00.000Z".len()..])
    };
    assert_eq!(identity(&rust), identity(&js), "session file");

    std::fs::remove_dir_all(&base).unwrap();
}
