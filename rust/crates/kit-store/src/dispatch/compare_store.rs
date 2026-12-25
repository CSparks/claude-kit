//! Agreement with the JavaScript on a fixture checkout: claims, holders, tickets, notes and the roster (compare.mjs).

use std::path::Path;

use kit_base::exec::git;
use kit_base::{jstext, Env};
use serde_json::{json, Value};

use super::agent_context::{waste_flag, HandoffSources};
use super::compare::Cases;
use super::context_breakdown::waste_of;
use super::dispatch_context::{handoff_block, waste_warning, HandoffQuery};
use super::inbox_rulings::unpromoted_rulings;
use super::{dispatch_job, gate_jobs, live_claims, ticket_store, Row};
use crate::checkout_holder::{Beat, Claim, Holders};
use crate::frameworks::turn_writes::record_turn_write;
use crate::session_overlap::OverlapQuery;
use crate::tickets::model_tag::Definitions;
use crate::turn_state::TurnStore;

const AGENT: &str = "abcdef123456";

fn write(root: &str, rel: &str, body: &str) -> String {
    let path = Path::new(root).join(rel);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("fixture folder");
    std::fs::write(&path, body).expect("fixture file");
    path.to_string_lossy().replace('\\', "/")
}

fn keep(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|l| l.to_string()).collect()
}

fn run_git(root: &str, env: &Env, args: &[&str]) -> String {
    let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
    all.extend_from_slice(args);
    git(&all, root, env).trim().to_string()
}

/// A transcript that is mostly one command's output.
fn wasteful(root: &str) -> String {
    let rows = [
        json!({ "type": "user", "message": { "content": "brief" } }),
        json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use", "id": "1", "name": "Bash", "input": { "command": "cargo test" } }] } }),
        json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "1", "content": "word ".repeat(40_000) }] } }),
    ];
    write(root, "wasteful.jsonl", &rows.iter().map(jstext::to_json).collect::<Vec<_>>().join("\n"))
}

#[test]
fn the_fixture_answers_match_the_javascript() {
    let base = std::env::temp_dir().join(format!("kit-dispatch-store-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("repo")).expect("fixture folder");
    let state = base.to_string_lossy().replace('\\', "/");
    let root = format!("{state}/repo");
    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_TURN_STATE", &state);
    env.set("CLAUDE_HOME", &state);
    let kit_root = kit_base::jspath::normalize(kit_base::jspath::Style::native(), concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."));
    let definitions = Definitions { env: &env, kit_root: &kit_root };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock").as_millis() as i64;
    let mut cases = Cases::default();

    run_git(&root, &env, &["init", "-q"]);
    let a = write(&root, "a.rs", "one");
    run_git(&root, &env, &["add", "a.rs"]);
    run_git(&root, &env, &["commit", "-qm", "one"]);
    let head = run_git(&root, &env, &["rev-parse", "HEAD"]);

    let turns = TurnStore { dir: state.clone(), uid: None, dry_run: false };
    let holders = Holders { dir: format!("{state}/holders") };
    write(&root, "a.rs", "two");
    let b = write(&root, "b.rs", "new");
    for file in [&a, &b] {
        record_turn_write(&turns, &root, file, "other", now, &env);
    }
    holders.beat(&Beat { tree: &root, session: "other", origin: "cli", now_ms: now, ..Default::default() });
    holders.claim_file(&Claim { tree: &root, session: "other", agent: "w", rel: "a.rs", head: &head, now_ms: now, ..Default::default() });

    let paths = vec!["a.rs".to_string(), "b.rs".to_string(), ".ai/x".to_string()];
    let authored = |_: &str, _: &str, _: &str| false;
    let query = OverlapQuery { holders: &holders, turns: &turns, tree: &root, session: "me", paths: &paths, now_ms: now, env: &env, authored_by_other: &authored };
    let found: Vec<Value> = live_claims::overlapping_holders(&query, "", &|_, _| String::new())
        .expect("registry")
        .iter()
        .map(|o| json!([o.holder["session"], o.files]))
        .collect();
    assert_eq!(found.len(), 1, "the fixture holds files");
    cases.add("overlapping", json!([{ "tree": root, "session": "me", "paths": paths, "now": now }]), found);
    let claimed: Vec<Value> = crate::agent_claims::claim_conflicts(&holders, &root, "me", "", "a.rs", now, &env).expect("registry").iter().map(|c| c["session"].clone()).collect();
    assert_eq!(claimed.len(), 1, "the fixture holds a claim");
    cases.add("claimants", json!([{ "tree": root, "session": "me", "rel": "a.rs", "now": now }]), claimed);

    write(&root, ".ai/tickets/AB-T1-fix.md", "---\nid: AB-T1\ntype: bug\nstatus: doing\ntitle: A fault\n---\n");
    write(&root, ".ai/requests/AB-T2-ask.md", "---\nid: AB-T2\nstatus: todo\ntitle: \"Quoted\"\n---\n");
    write(&root, ".ai/inbox/2026-01-02-0300-x.md", "(idea) a standing order: no worktrees\n");
    write(&root, ".ai/config.yml", "ids:\n  key: \"AB\"\n");
    let store = crate::cache::testing::hydrated(&root);
    for ticket in ["AB-T1", "AB-T2", "AB-T3"] {
        let meta = ticket_store::ticket_meta(&store, &root, ticket, &[]).map(|m| json!({ "type": m.kind, "status": m.status, "title": m.title }));
        cases.add("ticketMeta", json!([root, ticket]), meta.unwrap_or(Value::Null));
    }

    let rulings: Vec<Value> = unpromoted_rulings(&store, &root, now, "Chris").expect("the database answers").iter().map(|r| json!([r.id, r.age, r.title])).collect();
    assert_eq!(rulings.len(), 1);
    cases.add("unpromoted", json!([root, now]), rulings);

    let transcript = wasteful(&root);
    let row: Row = json!({ "id": AGENT, "status": "completed", "scope": "s", "tickets": ["AB-T1"], "targetRoot": root, "transcript": transcript })
        .as_object()
        .cloned()
        .expect("object");
    write(&root, ".ai/agents.jsonl", &jstext::to_json(&Value::Object(row.clone())));
    let rows = vec![row.clone()];
    let flag = waste_flag(&row, &env, &keep);
    assert!(flag.contains("WASTE"), "the fixture is wasteful");
    cases.add("wasteFlag", json!([row]), flag);
    cases.add("wasteWarning", json!([root]), json!(waste_warning(&rows, &env, &keep)));

    let notes = |repo: &str, ticket: &str| (repo == root && ticket == "AB-T1").then(String::new);
    let sources = HandoffSources { table: &[], definitions: &definitions, collapse: &keep, notes: &notes };
    for prompt in ["fix AB-T1", "fix AB-T1 [handoff-waived: gone]", "nothing cited"] {
        let block = handoff_block(&HandoffQuery { root: &root, prompt, footer: "f", rows: &rows, sources });
        assert_eq!(block.is_some(), prompt == "fix AB-T1", "{prompt}");
        cases.add("handoffBlock", json!([{ "root": root, "prompt": prompt, "footer": "f" }]), json!(block));
    }

    cases.check(&state);

    // A holder entry or a capability table that cannot be read is an error, never "nobody" or "no jobs".
    let mut folders = vec![base.join("holders")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).expect("registry").flatten() {
            if entry.path().is_dir() {
                folders.push(entry.path());
            } else {
                std::fs::write(entry.path(), "{half").expect("fixture file");
            }
        }
    }
    assert!(live_claims::overlapping_holders(&query, "", &|_, _| String::new()).is_err());
    let no_kit = Definitions { env: &env, kit_root: &state };
    assert!(gate_jobs::jobs_section(&no_kit, None).is_err());
    let input = json!({});
    assert!(dispatch_job::job_block(&dispatch_job::JobQuery { definitions: &no_kit, root: &root, input: &input, prompt: "", footer: "f" }).is_err());

    // A cache that says nothing, or half of something, is measured again and leaves no temporary file.
    let measured = waste_of(&transcript, &env, &keep).expect("measured");
    let folder = base.join("claude-kit-waste");
    for body in ["{\"key\":", "null"] {
        for entry in std::fs::read_dir(&folder).expect("cache folder").flatten() {
            std::fs::write(entry.path(), body).expect("fixture file");
        }
        assert_eq!(waste_of(&transcript, &env, &keep).expect("measured").to_value(), measured.to_value());
    }
    assert!(std::fs::read_dir(&folder).expect("cache folder").flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")));
    let _ = std::fs::remove_dir_all(base);
}
