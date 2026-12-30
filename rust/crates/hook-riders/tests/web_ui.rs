//! The web UI's start, against stand-ins for both servers. It starts at most three programs, each of which ends by itself
//! within two seconds.

use std::net::TcpListener;
use std::path::Path;
use std::time::{Duration, Instant};

use hook_core::testing::{TestCall, TEST_NOW_MS};
use hook_core::Answer;
use hook_parity::Side;
use hook_reply_rules::asked_page::questions_url;
use hook_riders::CHECKS;
use serde_json::{json, Value};

/// Writes its arguments and its folder beside itself.
const STAND_IN: &str = "require('node:fs').writeFileSync(__filename + '.ran', JSON.stringify({ args: process.argv.slice(2), cwd: process.cwd() }));";
const WAIT: Duration = Duration::from_secs(20);

/// A home whose published runtime holds a stand-in server.
fn machine() -> Side {
    let mut side = Side::new("web");
    // The stand-in is CommonJS: the folder says so for a `.mjs` name too, by loading it from one.
    side.write("runtime/current/server/index.mjs", "import { createRequire } from 'node:module'; createRequire(import.meta.url)('./stand-in.cjs');");
    side.write("runtime/current/server/stand-in.cjs", STAND_IN);
    let runtime = format!("{}/runtime", side.dir);
    side.env.set("CLAUDE_KIT_RUNTIME", &runtime);
    side
}

fn run(side: &Side, event: &str) -> Answer {
    run_later(side, event, 0)
}

fn run_later(side: &Side, event: &str, later_ms: i64) -> Answer {
    let rider = CHECKS.iter().find(|check| check.name() == "web-ui-ensure").expect("the rider is listed");
    let call = TestCall::new(json!({ "hook_event_name": event, "session_id": "s1" })).cwd(&side.repo).kit_root(&side.dir).now_ms(TEST_NOW_MS + later_ms);
    rider.run(&side.env.iter().fold(call, |call, (name, value)| call.env(name, value)).build()).expect("it never fails")
}

fn web(side: &Side, name: &str) -> String {
    format!("{}/claude-kit-web/{name}", side.env.get("CLAUDE_HOME").expect("a home of its own"))
}

/// What a stand-in wrote when it ran.
fn ran(file: &str) -> Value {
    let started = Instant::now();
    loop {
        if let Some(value) = std::fs::read_to_string(file).ok().and_then(|text| serde_json::from_str(&text).ok()) {
            return value;
        }
        assert!(started.elapsed() < WAIT, "{file} was not written");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_data_server_starts_once_and_not_while_one_runs_or_on_a_dry_run() {
    let mut side = machine();
    let server = format!("{}/runtime/current/server/stand-in.cjs.ran", side.dir);
    side.env.set("CLAUDE_KIT_GATE_DRY_RUN", "1");
    run(&side, "Stop");
    assert!(!Path::new(&web(&side, "active")).exists());
    side.env.remove("CLAUDE_KIT_GATE_DRY_RUN");

    std::fs::create_dir_all(web(&side, "")).unwrap();
    std::fs::write(web(&side, "server.json"), json!({ "pid": std::process::id(), "port": 1 }).to_string()).unwrap();
    run(&side, "Stop");
    assert!(Path::new(&web(&side, "active")).exists() && !Path::new(&web(&side, "starting.lock")).exists(), "one runs");

    std::fs::remove_file(web(&side, "server.json")).unwrap();
    run(&side, "Stop");
    assert!(ran(&server)["cwd"].as_str().unwrap().replace('\\', "/").ends_with("claude-kit-web"));
    std::fs::remove_file(&server).unwrap();
    run(&side, "Stop");
    std::thread::sleep(Duration::from_millis(500));
    assert!(!Path::new(&server).exists(), "the first one is still starting");
}

#[test]
fn the_page_server_starts_from_the_named_checkout_unless_its_port_answers() {
    let mut side = machine();
    std::fs::create_dir_all(web(&side, "")).unwrap();
    std::fs::write(web(&side, "server.json"), json!({ "pid": std::process::id(), "port": 1 }).to_string()).unwrap();
    side.write("kit/package.json", "{ \"name\": \"claude-kit\" }");
    side.write("kit/ui/vite.config.ts", "");
    side.write("kit/ui/node_modules/vite/bin/vite.js", STAND_IN);
    let vite = format!("{}/kit/ui/node_modules/vite/bin/vite.js.ran", side.dir);
    let kit = format!("{}/kit", side.dir);
    side.env.set("CLAUDE_KIT_REPO", &kit);

    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    side.env.set("KIT_VITE_PORT", &port);
    run(&side, "Stop");
    assert!(!Path::new(&web(&side, "vite.json")).exists(), "its port answers");
    drop(listener);
    run_later(&side, "Stop", 29_000);
    assert!(!Path::new(&web(&side, "vite-starting.lock")).exists(), "the last probe still counts");
    run_later(&side, "Stop", 31_000);
    assert_eq!(ran(&vite)["args"], json!(["--host", "127.0.0.1", "--port", port, "--strictPort"]));
    let lease = ran(&web(&side, "vite.json"));
    assert!(lease["pid"].is_u64() && lease["port"].to_string() == port, "{lease}");
}

#[test]
fn nothing_starts_and_the_one_port_is_named_when_the_published_copy_brings_its_page() {
    let mut side = machine();
    side.write("kit/package.json", "{ \"name\": \"claude-kit\" }");
    side.write("kit/ui/vite.config.ts", "");
    side.write("kit/ui/node_modules/vite/bin/vite.js", STAND_IN);
    let (kit, asked) = (format!("{}/kit", side.dir), web(&side, "../asked"));
    side.env.set("CLAUDE_KIT_REPO", &kit);
    let address = |side: &Side| {
        let env = side.env.iter().fold(kit_base::Env::empty(cfg!(windows)), |mut env, (name, value)| {
            env.set(name, value);
            env
        });
        questions_url(&asked, &env)
    };
    assert_eq!(address(&side), "http://127.0.0.1:5173/questions");

    side.write("runtime/current/scripts/q.mjs", "");
    side.write("runtime/current/web-page/index.html", "");
    side.env.remove("CLAUDE_KIT_REPO");
    assert_eq!(run(&side, "UserPromptSubmit"), Answer::pass(), "no checkout is needed for the page");
    side.env.set("CLAUDE_KIT_REPO", &kit);
    run(&side, "Stop");
    assert!(Path::new(&web(&side, "active")).exists());
    for lock in ["starting.lock", "vite-starting.lock"] {
        assert!(!Path::new(&web(&side, lock)).exists(), "{lock}");
    }
    assert_eq!(address(&side), "http://127.0.0.1:4319/questions");
}

#[test]
fn an_unset_checkout_is_told_once_and_where_it_is_read() {
    let side = machine();
    std::fs::create_dir_all(web(&side, "")).unwrap();
    std::fs::write(web(&side, "server.json"), json!({ "pid": std::process::id(), "port": 1 }).to_string()).unwrap();
    assert_eq!(run(&side, "Stop"), Answer::pass(), "nobody reads it there");
    assert!(run(&side, "UserPromptSubmit").context.is_some_and(|text| text.contains("kit-repo \"<path of the claude-kit checkout>\"")));
    assert_eq!(run(&side, "UserPromptSubmit"), Answer::pass());
}
