//! Store roots, closure scans, git state, transcripts and reconciling against the JavaScript twins, on a fixture of a
//! game repository with a framework submodule, a central store and a Claude home.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use kit_base::jspath::{self, Style};
use kit_base::{Clock, Env};
use kit_store::agent_reconcile::{reconcile_agents, Reconcile};
use kit_store::{closure_scans, framework_store, git_state, registry, session, store_link, subagent_transcript, unbounded};
use serde_json::{json, Value};

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn put(path: &str, text: &str) {
    std::fs::create_dir_all(Path::new(path).parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn git(repo: &str, args: &[&str]) {
    let done = Command::new("git").arg("-C").arg(repo).args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]).args(args).output().unwrap();
    assert!(done.status.success(), "git {args:?}");
}

#[test]
fn stores_scans_and_transcripts_agree_with_the_javascript() {
    let temp = jspath::realpath(&std::env::temp_dir().to_string_lossy()).unwrap();
    let base = join(&[&temp, &format!("kit-store-parity-stores-{}", std::process::id())]);
    let [game, plain, data, home, cache] = ["game", "plain", "data", "home", "cache"].map(|name| join(&[&base, name]));
    let central = join(&[&data, "projects", "engine"]);
    let registry_file = join(&[&base, "registry.json"]);

    put(&join(&[&game, ".ai", "config.yml"]), "key: G\n");
    put(&join(&[&game, ".ai", "inbox", "a.md"]), "x");
    put(&join(&[&game, ".ai", "inbox", "README.md"]), "x");
    put(&join(&[&game, ".ai", "tickets", "G-T1-a.md"]), "---\nid: G-T1\nstatus: review\n---\n");
    put(&join(&[&game, ".ai", "tickets", "G-T2-b.md"]), "---\nid: G-T2\nstatus: \"doing\"\nupdated: 2020-01-01T00:00:00Z\n---\n");
    put(&join(&[&game, ".ai", "tickets", "INDEX.md"]), "---\nstatus: review\n---\n");
    put(&join(&[&game, ".ai", "SESSION.md"]), "# s\n");
    put(&join(&[&game, "src", "a.rs"]), "a\n");
    put(&join(&[&game, "engine", ".git"]), "gitdir: ../.git/modules/engine\n");
    put(&join(&[&central, "config.yml"]), "key: E\n");
    std::fs::create_dir_all(&plain).unwrap();
    git(&game, &["init", "-q"]);
    git(&game, &["remote", "add", "origin", "git@host:owner/repo.git"]);
    git(&game, &["add", "src"]);
    git(&game, &["commit", "-q", "-m", "one"]);
    put(&join(&[&game, "src", "a.rs"]), "b\n");
    let reg = json!({ "dataRoot": data, "projects": { "engine": join(&[&base, "engine-checkout"]) } });
    put(&registry_file, &reg.to_string());

    let session_dir = join(&[&home, "projects", "p", "s1", "subagents"]);
    put(&join(&[&session_dir, "agent-limit.jsonl"]), "{\"message\":1}\n{\"isApiErrorMessage\":true,\"error\":\"rate_limit\",\"message\":{\"content\":\"rate limit reached\"}}\n");
    put(&join(&[&session_dir, "agent-stop.jsonl"]), "{\"type\":\"user\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"[Request interrupted by user]\"}]}}\n{\"x\":1}\n");
    let clock = Clock::system();
    let later = clock.now_ms + 3_600_000;
    let rows = json!([
        { "id": "limit", "status": "in-flight", "firstSeen": "2020-01-01T00:00:00.000Z", "model": "m" },
        { "id": "stop", "status": "in-flight", "ts": "2020-01-01T00:00:00.000Z", "targetRoot": plain },
        { "id": "none", "status": "in-flight", "ts": "2020-01-01T00:00:00.000Z" },
        { "id": "limit", "status": "done", "ts": "2020-01-01T00:00:00.000Z" },
    ]);
    let input = json!({ "game": game, "plain": plain, "central": central, "home": home, "rows": rows, "now": later });

    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("parity_stores.mjs");
    let mut node = Command::new("node")
        .arg(script)
        .env("CLAUDE_KIT_REGISTRY", &registry_file)
        .env("CLAUDE_KIT_CACHE_DIR", join(&[&cache, "js"]))
        .env("CLAUDE_KIT_HOLDERS_DIR", join(&[&base, "holders"]))
        .env_remove("CLAUDE_KIT_UNBOUNDED_AI")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    node.stdin.take().unwrap().write_all(input.to_string().as_bytes()).unwrap();
    let output = node.wait_with_output().unwrap();
    assert!(output.status.success(), "the JavaScript side failed");
    let expected: Value = serde_json::from_slice(&output.stdout).unwrap();
    let same = |key: &str, got: Value| assert_eq!(got, expected[key], "{key}");

    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_REGISTRY", &registry_file);
    env.set("CLAUDE_KIT_CACHE_DIR", &join(&[&cache, "rust"]));
    env.remove("CLAUDE_KIT_UNBOUNDED_AI");
    let sub = join(&[&game, "engine"]);
    let resolve = |start: &str| unbounded::resolve_store_root(start, &env);
    same("roots", json!([resolve(&join(&[&game, "src"])), resolve(&sub), resolve(&plain), framework_store::framework_store_root(&sub, Some(&game), &env)]));
    same("message", json!(unbounded::no_store_message(&plain, &env)));
    same("unbounded", json!([unbounded::unbounded_ai_dir(&env, &plain), unbounded::is_unbounded(&game, &env, &plain)]));
    let via_link = store_link::store_root_of("engine", &central, &registry_file);
    same("linked", json!(via_link));
    let read = registry::read_registry(&registry_file);
    same("checkout", json!([store_link::checkout_of_store_root(&via_link, &read, &registry_file), store_link::checkout_of_store_root(&game, &read, &registry_file)]));

    let store = kit_store::cache::testing::hydrated(&game);
    let inbox = closure_scans::scan_inbox(&store, &game, 0, clock.now_ms).unwrap();
    same("inbox", json!({ "total": inbox.total, "stale": inbox.stale, "oldestDays": inbox.oldest_days }));
    let review = closure_scans::scan_review_queue(&store, &game, clock.now_ms).unwrap();
    same("review", json!({ "count": review.count, "oldestDays": review.oldest_days, "ids": review.ids }));
    let stale = closure_scans::scan_stale_doing_tickets(&store, &game, 1000.0, clock.now_ms, clock.utc_offset_secs).unwrap();
    same("stale", json!([stale.count, stale.ids]));
    let staleness = session::session_stale(&game, clock.now_ms, &env);
    same("session", json!({ "stale": staleness.stale, "sessionDays": staleness.session_days }));
    let wip = git_state::wip_summary(&game, &env);
    same("wip", json!({ "clean": wip.clean, "dirty": wip.dirty, "unpushed": wip.unpushed }));
    same("ahead", git_state::ahead_behind(&game, None, &env, &base).map_or(Value::Null, |a| json!({ "ahead": a.ahead, "behind": a.behind, "diverged": a.diverged })));
    same("remote", json!(git_state::remote_web_url(&game, &env)));

    let list = rows.as_array().unwrap();
    env.set("CLAUDE_HOME", &home);
    let dirs = subagent_transcript::claude_home(&env);
    same("paths", list.iter().map(|r| json!(subagent_transcript::transcript_paths(r, &dirs))).collect());
    same("live", list.iter().map(|r| json!(subagent_transcript::is_live(r, later, &dirs))).collect());
    same("inSession", list.iter().map(|r| json!(subagent_transcript::in_session(r, "s1", &dirs))).collect());
    same("stopped", list.iter().map(|r| json!(subagent_transcript::stopped_by_harness(r, &dirs))).collect());
    // `plain` is registered, so the row that names it may send git there.
    let mut machine = registry::read_registry(&registry_file);
    machine.projects.insert("plain".into(), plain.clone().into());
    let mut written = Vec::new();
    let reconciled = reconcile_agents(
        list,
        &mut Reconcile {
            root: &game,
            now_ms: later,
            utc_offset_secs: clock.utc_offset_secs,
            claude_home: &dirs,
            registry: &machine,
            update: &mut |root, id, patch| written.push(json!([root, id, patch])),
            wip_of: &|_, _| vec!["M a".to_string()],
            release: &|_, _| {},
            env: &env,
        },
    );
    same("reconciled", json!(reconciled));
    same("written", json!(written));

    // The link goes first, so removing the fixture never follows it.
    let link = join(&[&via_link, ".ai"]);
    if cfg!(windows) { std::fs::remove_dir(&link) } else { std::fs::remove_file(&link) }.unwrap();
    std::fs::remove_dir_all(&base).unwrap();
}
