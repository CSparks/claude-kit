//! The kit's own page from its sources to a browser's requests: HEAD of this checkout published with the real cargo, the service
//! of that copy started on a home, a store and a port of its own. It takes minutes, so it runs only when asked for:
//!
//! `KIT_PAGE_RUNTIME=<folder> cargo test -p kit-publish --test whole_page -- --ignored`
//!
//! The folder is a runtime folder of the test's own. A copy of HEAD with its programs in it saves their build.

mod place;

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use std::{fs, net, thread};

use kit_base::jspath;
use kit_service_link::http;
use place::{Place, PUBLISH};
use serde_json::{json, Value};

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const EXE: &str = std::env::consts::EXE_SUFFIX;
const WAIT: Duration = Duration::from_secs(20);
const STARTS: Duration = Duration::from_secs(90);
const LOG: &str = "home/.claude/claude-kit-asked/events.jsonl";
const TICKET: &str = "store/.ai/tickets/TST-T001-one.md";

struct Service(Child);

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn fill(place: &Place) {
    let dir = &place.dir;
    dir.write("store/.ai/config.yml", "ids:\n  key: \"TST\"\n  prefix: \"TST-T\"\n  pad: 3\n");
    dir.write(TICKET, "---\nid: TST-T001\ntitle: one\ntype: feature\nstatus: doing\npriority: high\n---\n\n## Notes\n\n## History\n- [2026-07-23 10:00] (created) feature\n");
    dir.write("registry.json", &json!({ "user": "ann", "projects": { "store": dir.path("store") } }).to_string());
    let asked = json!({ "t": "asked", "id": "qa-one", "at": "2026-12-08T03:00:00.000Z", "project": "store", "session": "s1", "key": "qa-one", "words": "Is it cold?", "message": "Is it cold?", "source": "prompt" });
    let answered = json!({ "t": "answered", "id": "qa-one", "at": "2026-12-08T03:10:00.000Z", "session": "cli", "text": "Yes." });
    dir.write(LOG, &format!("{asked}\n{answered}\n"));
}

#[test]
#[ignore = "builds the kit's page"]
fn the_kit_s_own_page_is_built_put_in_a_copy_and_served_from_it() {
    let runtime = std::env::var("KIT_PAGE_RUNTIME").expect("a runtime folder of the test's own");
    let place = Place::new("whole-page");
    let mut env = place.env.clone();
    env.set("npm_lifecycle_event", PUBLISH);
    let words = ["--repo", KIT, "--runtime", &runtime].map(str::to_string).to_vec();
    let started = Instant::now();
    let answer = kit_publish::run(&kit_store::command::Call::new(words, KIT.to_string(), env, String::new(), kit_base::Clock::system().now_ms)).unwrap();
    assert_eq!(answer.code, 0, "{}{}", answer.stdout, answer.stderr);
    println!("published in {} s: {}", started.elapsed().as_secs(), answer.stdout);

    fill(&place);
    let port = net::TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    let copy = jspath::realpath(&format!("{runtime}/current")).unwrap();
    let mut env = place.env.clone();
    for (name, value) in [("KIT_SERVER_PORT", port.to_string()), ("CLAUDE_KIT_RUNTIME", runtime.clone()), ("CLAUDE_KIT_DB", place.dir.path("db/kit.sqlite")), ("CLAUDE_KIT_BUG_STORE", place.dir.path("bugs")), ("KIT_API_AUTOCOMMIT", "0".into()), ("KIT_HOOKS_CLAUDE_CHECK", "none".into())] {
        env.set(name, &value);
    }
    let mut command = Command::new(format!("{copy}/bin/hook-service{EXE}"));
    command.args(["--root", &copy]).env_clear().envs(env.iter()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut service = Service(command.spawn().unwrap());

    let read = |path: &str| http::send(port, "GET", path, &[], "", WAIT).ok().filter(|(status, _)| *status == 200).map(|(_, text)| text);
    let started = Instant::now();
    // The first read of the stores is over when the projects are there.
    while read("/api/projects").is_none() {
        assert!(service.0.try_wait().unwrap().is_none() && started.elapsed() < STARTS, "the page's service does not answer");
        thread::sleep(Duration::from_millis(50));
    }
    let index = fs::read_to_string(format!("{copy}/web-page/index.html")).unwrap();
    assert_eq!((read("/").as_ref(), read("/questions").as_ref()), (Some(&index), Some(&index)));
    assert_eq!(read("/page.js"), fs::read_to_string(format!("{copy}/web-page/page.js")).ok());
    let is_served = |path: &str| http::send(port, "HEAD", path, &[], "", WAIT).is_ok_and(|(status, _)| status == 200);
    assert!(["/page_bg.wasm", "/page.css", "/favicon.svg"].iter().all(|path| is_served(path)));
    let listed: Value = serde_json::from_str(&read("/api/questions").unwrap()).unwrap();
    assert_eq!((&listed["data"]["records"][0]["id"], &listed["data"]["records"][0]["unseen"]), (&json!("qa-one"), &json!(true)));

    let post = |path: &str, body: Value| http::send(port, "POST", path, &[("content-type", "application/json")], &body.to_string(), WAIT).unwrap();
    let (status, text) = post("/api/questions/seen", json!({ "upTo": "2026-12-08T04:00:00.000Z" }));
    assert!(status < 300, "{status} {text}");
    let log = fs::read_to_string(place.dir.path(LOG)).unwrap();
    assert!(log.lines().last().unwrap().contains(r#""t":"seen""#), "{log}");
    let (status, text) = post("/api/projects/TST/tickets/TST-T001/comments", json!({ "text": "answered on the page", "author": "user" }));
    assert_eq!(status, 201, "{text}");
    assert!(fs::read_to_string(place.dir.path(TICKET)).unwrap().contains("answered on the page"));
}
