//! Cases of the JavaScript tests that need files: agent definitions, transcripts, the roster and linked anchors.

use std::fs;
use std::process::Command;

use kit_base::Env;
use serde_json::{json, Value};

use super::{kit_root, Fixture};
use crate::registry::{read_registry, Registry};
use crate::tickets::agent_roster::{append_row, ending_row, partition_agents, read_agents, record_agent, Row, AGENT_ROSTER_TAIL, AGENT_STALE_MS};
use crate::tickets::check_fault::file_tickets;
use crate::tickets::anchor_guard::{assert_safe_anchor, assert_safe_backup_folder};
use crate::tickets::id_utils::holder_of_free;
use crate::tickets::model_tag::{latest_assistant_model, Definitions};
use crate::tickets::tool_write_compact::{compact_tool_writes, COMPACT_AT_BYTES, RETAIN_MS};
use crate::tickets::tool_write_ledger::{append_tool_write_entries, tool_write_entries, tool_write_hashes, TOOL_WRITE_ENTRIES_MAX};
use crate::turn_state::TurnStore;

/// 4 programs, one after the other when it passes; each ends by itself.
#[test]
fn a_burst_of_faults_starts_one_filer_at_a_time() {
    let kit = Fixture::new("filers");
    let filer = "import { rmSync, writeFileSync } from 'node:fs';\nlet read = '';\nfor await (const part of process.stdin) read += part;\n\
        writeFileSync('running', '', { flag: 'wx' });\nawait new Promise((done) => setTimeout(done, 100));\nrmSync('running');\nconsole.log(`filed ${JSON.parse(read)[0]}`);\n";
    let file = kit.write("hooks/lib/check-fault-file.mjs", filer);
    let root = file.ancestors().nth(3).unwrap().to_string_lossy().into_owned();
    let env = filing_env(&root);
    std::thread::scope(|scope| {
        for i in 0..4 {
            let (env, root) = (&env, &root);
            scope.spawn(move || assert_eq!(file_tickets(env, root, root, &[json!(i)])[0], format!("filed {i}"), "another filer ran beside it"));
        }
    });
}

/// The first filer hangs past its limit and is stopped; the second notes what it was given.
#[test]
fn a_filing_cut_off_at_its_limit_is_filed_by_the_next_one() {
    let kit = Fixture::new("cut-off");
    let filer = "import { existsSync, writeFileSync } from 'node:fs';\nlet read = '';\nfor await (const part of process.stdin) read += part;\n\
        if (!existsSync('hung')) { writeFileSync('hung', ''); await new Promise((done) => setTimeout(done, 30000)); }\n\
        writeFileSync('given', read);\nfor (const ticket of JSON.parse(read)) console.log(`filed ${ticket.shape}`);\n";
    let file = kit.write("hooks/lib/check-fault-file.mjs", filer);
    let root = file.ancestors().nth(3).unwrap().to_string_lossy().into_owned();
    let env = filing_env(&root);
    let filing = |shape: &str| file_tickets(&env, &root, &root, &[json!({ "shape": shape })]);
    let given = || fs::read_to_string(format!("{root}/given")).expect("the filer ran to its end");

    assert_eq!(filing("cut:off"), [""]);
    let next = filing("next:one");
    assert!(given().contains("cut:off"), "the stopped filing is lost: {}", given());
    assert_eq!(next, ["filed next:one"], "the ids answer the caller's tickets alone");
    filing("third:one");
    assert!(!given().contains("cut:off"), "a filed one is not filed again: {}", given());
}

/// The first filer ends well and answers no ticket number.
#[test]
fn a_filing_that_answers_no_ticket_is_filed_by_a_later_one() {
    let kit = Fixture::new("no-id");
    let filer = "import { existsSync, writeFileSync } from 'node:fs';\nlet read = '';\nfor await (const part of process.stdin) read += part;\n\
        const first = !existsSync('answered');\nwriteFileSync('answered', '');\nwriteFileSync('given', read);\n\
        for (const ticket of JSON.parse(read)) console.log(first ? '' : `filed ${ticket.shape}`);\n";
    let file = kit.write("hooks/lib/check-fault-file.mjs", filer);
    let root = file.ancestors().nth(3).unwrap().to_string_lossy().into_owned();
    let env = filing_env(&root);
    let filing = |shape: &str| file_tickets(&env, &root, &root, &[json!({ "shape": shape })]);

    assert_eq!(filing("no:number"), [""]);
    filing("next:one");
    let given = fs::read_to_string(format!("{root}/given")).expect("the filer ran");
    assert!(given.contains("no:number"), "the unfiled ticket is lost: {given}");
}

/// A filing's environment with its own home and a named throwaway store.
fn filing_env(root: &str) -> Env {
    let mut env = Env::from_process();
    env.set("CLAUDE_HOME", &format!("{root}/home"));
    env.set("CLAUDE_KIT_BUG_STORE", root);
    env
}

#[test]
fn a_test_run_that_names_no_store_files_nothing_and_keeps_nothing() {
    let kit = Fixture::new("unnamed");
    let filer = "import { writeFileSync } from 'node:fs';\nwriteFileSync('given', '');\nconsole.log('filed');\n";
    let file = kit.write("hooks/lib/check-fault-file.mjs", filer);
    let root = file.ancestors().nth(3).unwrap().to_string_lossy().into_owned();
    let mut env = filing_env(&root);
    env.remove("CLAUDE_KIT_BUG_STORE");
    env.remove("CLAUDE_KIT_REGISTRY");
    env.remove("CLAUDE_KIT_UNDER_TEST");

    assert_eq!(file_tickets(&env, &root, &root, &[json!({ "shape": "unnamed:store" })]), [""]);
    assert!(!kit.path.join("given").exists(), "the filer ran");
    assert!(!kit.path.join("home/claude-kit-unfiled").exists(), "a later filing would file it");
}

fn row(value: Value) -> Row {
    value.as_object().cloned().unwrap()
}

#[test]
fn a_dispatch_runs_on_the_call_model_then_the_pin_then_the_session() {
    let repo = Fixture::new("definitions");
    repo.write(".claude/agents/proj-splitter.md", "---\nname: proj-splitter\nmodel: haiku\njob: Fix\ntools: Read, Grep\n---\nbody\n");
    repo.write(".claude/agents/proj-unpinned.md", "---\nname: proj-unpinned\ntools: '*', *\n---\n");
    let transcript = repo.write("t.jsonl", "{\"type\":\"user\"}\n{\"type\":\"assistant\",\"message\":{\"model\":\"claude-fable-5\"}}\n")
        .to_string_lossy()
        .into_owned();
    let mut env = Env::from_process();
    env.remove("CLAUDE_PLUGIN_ROOT");
    let kit = kit_root();
    let definitions = Definitions { env: &env, kit_root: &kit };
    let root = repo.text();
    let resolve = |input: Value| definitions.resolve_dispatch_model(&root, &input, &json!({"transcript_path": transcript}));
    assert_eq!(resolve(json!({"model": "sonnet", "subagent_type": "proj-splitter"})), "sonnet");
    assert_eq!(resolve(json!({"subagent_type": "proj-splitter", "model": "  "})), "haiku");
    assert_eq!(resolve(json!({"subagent_type": "claude-kit:proj-unpinned"})), "claude-fable-5");
    assert_eq!(definitions.pinned_model(&kit, "researcher"), "");
    assert_eq!(definitions.definition_job(&root, "proj-splitter"), "fix");
    assert_eq!(definitions.definition_tools(&root, "proj-splitter"), Some(vec!["Read".to_string(), "Grep".to_string()]));
    assert_eq!(definitions.definition_tools(&root, "proj-unpinned"), None);
    assert_eq!(definitions.row_model(&root, &json!({"prompt": "[allow-fable: judge]"}), &json!({})), "fable");
    assert_eq!(definitions.row_model(&root, &json!({}), &json!({})), "");
    assert_eq!(latest_assistant_model(&repo.path.join("none").to_string_lossy()), "");
}

#[test]
fn a_finished_row_stays_finished_and_old_live_rows_are_stale() {
    let repo = Fixture::new("roster");
    let root = repo.text();
    let env = &Env::empty(cfg!(windows));
    record_agent(&root, &row(json!({"id": "a1", "status": "in-flight"})), 0, None, env);
    record_agent(&root, &row(json!({"id": "a2", "status": "in-flight", "model": "opus"})), 1000, None, env);
    repo.write(".ai/agents.jsonl", &format!("{}not json\n", fs::read_to_string(repo.path.join(".ai/agents.jsonl")).unwrap()));
    let ending = |id: &str| ending_row(&root, &json!(id), &row(json!({"status": "done"})));
    append_row(&root, &ending("a2").expect("a live agent"), 2000, None, env).expect("written");
    assert_eq!((ending("a2"), ending("zz")), (None, None));
    let mut reconcile = |rows: &[Row]| {
        let mut verdict = rows[0].clone();
        verdict.insert("status".into(), json!("killed"));
        vec![verdict]
    };
    assert_eq!(read_agents(&root, 400, Some(&mut reconcile))[0]["status"], "killed");
    let parts = partition_agents(read_agents(&root, 400, None), AGENT_STALE_MS);
    assert_eq!((parts.in_flight.len(), parts.finished.len(), parts.stale.len()), (1, 1, 1));
    assert_eq!(read_agents(&root, 1, None)[0]["model"], "opus");
}

/// One run of a hook asks for the list several times, so a list that stands still is parsed once.
#[test]
fn a_list_that_keeps_its_time_and_size_is_not_parsed_again_and_a_written_one_is() {
    let repo = Fixture::new("roster-kept");
    let root = repo.text();
    let list = repo.path.join(".ai/agents.jsonl");
    let at = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    let write = |text: &str| {
        repo.write(".ai/agents.jsonl", text);
        fs::File::options().write(true).open(&list).unwrap().set_modified(at).unwrap();
    };
    let ids = || -> Vec<Value> { read_agents(&root, AGENT_ROSTER_TAIL, None).iter().map(|r| r["id"].clone()).collect() };
    write("{\"id\":\"a1\"}\n");
    assert_eq!(ids(), [json!("a1")]);
    write("{\"id\":\"a2\"}\n");
    assert_eq!(ids(), [json!("a1")], "the same time and size read the file again");
    write("{\"id\":\"a1\"}\n{\"id\":\"a3\"}\n");
    assert_eq!(ids(), [json!("a1"), json!("a3")]);
}

/// A store holds thousands of items, and a free id is carried by none of them.
#[test]
fn a_free_id_is_looked_for_without_opening_an_unchanged_item_and_an_unread_one_is_an_error() {
    let repo = Fixture::new("free-id");
    let text = |path: std::path::PathBuf| path.to_string_lossy().into_owned();
    let (ai, cache) = (text(repo.path.join(".ai")), text(repo.path.join("cache")));
    let holder = |id: &str| holder_of_free(&ai, id, &cache);
    let at = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    let write = |id: &str| {
        let file = repo.write(".ai/notes/loose.md", &format!("---\nid: {id}\n---\n"));
        fs::File::options().write(true).open(file).unwrap().set_modified(at).unwrap();
    };
    repo.write(".ai/tickets/archive/ZZ-T001-named.md", "---\nid: ZZ-T001\n---\n");
    write("ZZ-T007");
    assert_eq!(holder("ZZ-T001").unwrap().as_deref(), Some("tickets/archive/ZZ-T001-named.md"));
    assert_eq!(holder("ZZ-T007").unwrap().as_deref(), Some("notes/loose.md"), "an id only the text carries");
    assert_eq!(holder("ZZ-T002").unwrap(), None);
    write("ZZ-T008");
    assert_eq!(holder("ZZ-T008").unwrap(), None, "the same time and size opened the file again");
    write("ZZ-T0088");
    assert_eq!(holder("ZZ-T0088").unwrap().as_deref(), Some("notes/loose.md"));
    // A folder by an item's name lets itself be listed and not read.
    fs::create_dir_all(repo.path.join(".ai/notes/unread.md")).unwrap();
    assert!(holder("ZZ-T002").is_err(), "nobody knows the id of an unread item");
}

/// The list is read from its end: rows wider than the first piece read, and a tail that ends on a line's first byte.
#[test]
fn the_last_rows_are_the_same_however_long_the_list_and_its_lines() {
    let repo = Fixture::new("roster-tail");
    let root = repo.text();
    let last_ids = |tail: usize| -> Vec<String> { read_agents(&root, tail, None).iter().map(|r| r["id"].as_str().unwrap().to_string()).collect() };
    for width in [1usize, 60, 3000, 200_000] {
        let line = |i: usize| format!("{{\"id\":\"é{i}\",\"ts\":\"2026-01-01T00:00:{i:02}.000Z\",\"task\":\"{}\"}}\n", "é".repeat(width));
        repo.write(".ai/agents.jsonl", &(0..40).map(line).collect::<String>());
        for tail in [1usize, 7, 39, 40, 41, 400] {
            let want: Vec<String> = (40usize.saturating_sub(tail)..40).map(|i| format!("é{i}")).collect();
            assert_eq!(last_ids(tail), want, "tail {tail}, lines of {width}");
        }
    }
}

#[test]
fn the_ledger_caps_one_path_and_keeps_the_others() {
    let fixture = Fixture::new("ledger");
    let turns = TurnStore { dir: fixture.path.join("turns").to_string_lossy().into_owned(), uid: None, dry_run: false };
    let root = fixture.text();
    append_tool_write_entries(&turns, &root, &[json!({"p": "other", "h": "o"})]);
    let many: Vec<Value> = (0..=TOOL_WRITE_ENTRIES_MAX).map(|i| json!({"p": "busy", "h": i.to_string()})).collect();
    append_tool_write_entries(&turns, &root, &many);
    let busy = tool_write_entries(&turns, &root, "busy");
    assert_eq!((busy.len(), busy[0]["h"].as_str()), (TOOL_WRITE_ENTRIES_MAX, Some("1")));
    assert_eq!(tool_write_entries(&turns, &root, "other").len(), 1);
    assert_eq!(tool_write_hashes(&turns, &root)["busy"].len(), TOOL_WRITE_ENTRIES_MAX + 1);
    // A path the ledger's JSON escapes is still found, and another path's line that names it is not its own.
    let odd = "a \"b\"\\\u{e9}.rs";
    append_tool_write_entries(&turns, &root, &[json!({"p": odd, "h": "q"}), json!({"p": "else", "w": odd})]);
    assert_eq!(tool_write_entries(&turns, &root, odd).len(), 1);
}

#[test]
fn compaction_drops_only_old_entries_of_committed_files() {
    let fixture = Fixture::new("ledger-compact");
    let repo = fixture.path.join("repo");
    fs::create_dir_all(&repo).unwrap();
    let root = repo.to_string_lossy().into_owned();
    let git = |args: &[&str]| {
        let identity = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"];
        assert!(Command::new("git").args(identity).args(args).current_dir(&repo).output().unwrap().status.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    for name in ["done.rs", "stashed.rs", "edited.rs", "moved.rs"] {
        fs::write(repo.join(name), name).unwrap();
    }
    git(&["add", "-A"]);
    git(&["commit", "-qm", "one"]);
    fs::write(repo.join("stashed.rs"), "held").unwrap();
    git(&["stash", "-q"]);
    fs::write(repo.join("edited.rs"), "changed").unwrap();
    fs::write(repo.join("New File.rs"), "new").unwrap();
    git(&["mv", "moved.rs", "renamed.rs"]);

    let turns = TurnStore { dir: fixture.path.join("turns").to_string_lossy().into_owned(), uid: None, dry_run: false };
    let now = RETAIN_MS * 3;
    let entry = |p: &str, ts: i64| json!({ "p": p, "h": "x".repeat(1024), "ts": ts });
    let filler: Vec<Value> = (0..COMPACT_AT_BYTES / 1024).map(|_| entry("done.rs", 0)).collect();
    append_tool_write_entries(&turns, &root, &filler);
    let held = ["stashed.rs", "edited.rs", "New File.rs", "moved.rs", "renamed.rs"];
    append_tool_write_entries(&turns, &root, &held.map(|p| entry(p, 0)));
    append_tool_write_entries(&turns, &root, &[entry("done.rs", now - 1)]);

    compact_tool_writes(&turns, &root, now, &Env::from_process());
    let kept = tool_write_hashes(&turns, &root);
    assert!(held.iter().all(|p| kept.contains_key(*p)), "{:?}", kept.keys());
    assert_eq!(tool_write_entries(&turns, &root, "done.rs").len(), 1);
}

fn link(target: &str, at: &str) {
    #[cfg(windows)]
    let made = Command::new("cmd").args(["/c", "mklink", "/J", at, target]).output().unwrap().status.success();
    #[cfg(not(windows))]
    let made = std::os::unix::fs::symlink(target, at).is_ok();
    assert!(made, "could not link {at} to {target}");
}

#[test]
fn only_the_configured_store_mount_is_written_through() {
    let base = Fixture::new("anchor");
    let dir = |rel: &str| {
        let path = base.path.join(rel);
        fs::create_dir_all(&path).unwrap();
        path.to_string_lossy().into_owned()
    };
    let at = |repo: &str| std::path::Path::new(repo).join(".ai").to_string_lossy().into_owned();
    let data = dir("data");
    let proj = dir("data/projects/proj");
    let other = dir("data/projects/other");
    let unbounded = dir("data/unbounded/.ai");
    let (repo, stray, plain) = (dir("repo"), dir("stray"), dir("plain"));
    link(&proj, &at(&repo));
    link(&other, &at(&stray));
    let registry_file = base.path.join("registry.json").to_string_lossy().into_owned();
    let write = |value: Value| {
        base.write("registry.json", &value.to_string());
        read_registry(&registry_file)
    };
    let check = |root: &str, registry: &Registry, unbounded: Option<&str>| assert_safe_anchor(root, registry, &registry_file, unbounded);
    let registry = write(json!({"dataRoot": data, "projects": {"proj": repo, "other": plain, "stray": stray}}));
    assert_eq!(check(&repo, &registry, None), Ok(()));
    assert!(check(&stray, &registry, None).unwrap_err().contains("does not lead to this project's configured store"));
    assert!(check(&repo, &write(json!({"dataRoot": data, "projects": {}})), None).is_err());
    let sneaky = dir("sneaky");
    link(&data, &at(&sneaky));
    assert!(check(&sneaky, &write(json!({"dataRoot": data, "projects": {"a..b": sneaky}})), None).is_err());
    let own = std::path::Path::new(&unbounded).parent().unwrap().to_string_lossy().into_owned();
    assert_eq!(check(&own, &registry, Some(&unbounded)), Ok(()));

    // The machine-local store root beside the registry stands for its own project and no other.
    let (store_root, crossed) = (dir("claude-kit-store-roots/proj"), dir("claude-kit-store-roots/other"));
    let (ghost, elsewhere) = (dir("claude-kit-store-roots/ghost"), dir("nested/claude-kit-store-roots/proj"));
    link(&proj, &at(&store_root));
    link(&proj, &at(&crossed));
    link(&dir("data/projects/ghost"), &at(&ghost));
    link(&proj, &at(&elsewhere));
    assert_eq!(check(&store_root, &registry, None), Ok(()));
    for refused in [&crossed, &ghost, &elsewhere] {
        assert!(check(refused, &registry, None).is_err(), "{refused}");
    }

    let ai = dir("plain/.ai");
    assert_eq!(check(&plain, &registry, None), Ok(()));
    let backups = std::path::Path::new(&ai).join(".session-backups").to_string_lossy().into_owned();
    assert_eq!(assert_safe_backup_folder(&ai, &backups), Ok(()));
    link(&dir("behind"), &backups);
    assert!(assert_safe_backup_folder(&ai, &backups).unwrap_err().contains("is a link; backups are not written through it"));
    assert!(assert_safe_backup_folder(&ai, &proj).unwrap_err().contains("resolves outside"));
}
