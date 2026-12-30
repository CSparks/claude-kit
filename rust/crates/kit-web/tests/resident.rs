//! The page as the hook service serves it: when it does, on whose port, and how the next service gets it.

mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

use common::{Client, Store, PAGE};
use kit_base::exec::git_try;
use kit_base::Env;
use kit_web::resident::Resident;
use serde_json::Value;

const LEASE: &str = "home/claude-kit-web/server.json";
const LOOK: Duration = Duration::from_millis(50);
/// An open stream ends at its next look at the questions.
const HANDED_OVER: Duration = Duration::from_secs(10);

/// A published copy of the kit under this name, with its page.
fn copy(store: &Store, name: &str) -> String {
    store.write(&format!("runtime/{name}/web-page/index.html"), PAGE);
    store.path(&format!("runtime/{name}"))
}

fn env(store: &Store, port: u16) -> Env {
    let mut env = store.env();
    env.set("KIT_SERVER_PORT", &port.to_string());
    env
}

fn lease(store: &Store) -> Value {
    serde_json::from_str(&store.read(LEASE)).unwrap()
}

fn shown_by(client: &Client) -> String {
    client.get("/api/resident").data()["root"].as_str().unwrap().to_string()
}

#[test]
fn only_a_published_copy_with_a_built_page_serves_one() {
    let store = Store::new("whose");
    let checkout = copy(&store, "claude-kit");
    store.write("runtime/abc1234/scripts/q.mjs", "");
    for root in [checkout, store.path("runtime/abc1234")] {
        assert!(Resident::of(&store.env(), &root).is_none(), "{root}");
    }
    assert!(Resident::of(&store.env(), &copy(&store, "abc1235")).is_some());
}

#[test]
fn a_port_in_use_is_waited_for_and_the_next_service_gets_it() {
    let store = Store::new("port");
    store.fill();
    let taken = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let client = Client { port: taken.local_addr().unwrap().port() };
    let env = env(&store, client.port);
    let (old, new) = (copy(&store, "abc1234"), copy(&store, "abc1235"));

    let mut first = Resident::of(&env, &old).unwrap();
    first.look();
    assert!(first.quiet_for().is_none() && !store.base.join(LEASE).exists(), "another process has the port");
    drop(taken);
    first.look();
    assert!(first.quiet_for().is_some());
    assert_eq!((lease(&store)["pid"].as_u64(), lease(&store)["port"].as_u64()), (Some(std::process::id().into()), Some(client.port.into())));
    assert!(lease(&store)["dbPath"].as_str().is_some_and(|path| path.ends_with("workflow.db")));
    assert_eq!((client.get("/").text, shown_by(&client)), (PAGE.to_string(), old));

    let open = client.open("/api/questions/stream");
    first.leave();
    assert!(!store.base.join(LEASE).exists());
    let mut second = Resident::of(&env, &new).unwrap();
    let left = Instant::now();
    while second.quiet_for().is_none() {
        assert!(left.elapsed() < HANDED_OVER, "the port was not given back");
        sleep(LOOK);
        second.look();
    }
    assert_eq!(shown_by(&client), new);
    drop(open);

    store.write(LEASE, r#"{"pid":1,"port":1}"#);
    second.leave();
    assert_eq!(lease(&store)["pid"], 1, "the lease of another process stays");
}

/// The service ends while the page still sends a comment.
#[test]
fn a_request_that_runs_when_the_service_leaves_is_answered_and_committed() {
    let store = Store::new("late");
    store.fill();
    let root = store.path("repos/fixture-proj");
    let git = |args: &[&str]| git_try(args, &root, &Env::from_process()).out;
    for args in [&["init", "-q"][..], &["config", "user.email", "test@example.com"], &["config", "user.name", "test"], &["add", "."], &["commit", "-qm", "seed"]] {
        git(args);
    }
    let port = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    let mut env = env(&store, port);
    env.set("KIT_API_AUTOCOMMIT", "1");
    env.set("KIT_API_AUTOCOMMIT_DELAY_MS", "600000");
    let mut service = Resident::of(&env, &copy(&store, "abc1234")).unwrap();
    service.look();

    let (client, text) = (Client { port }, r#"{"text":"said at the last moment"}"#);
    let mut asked = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(asked, "POST /api/projects/TST/tickets/TST-T001/comments HTTP/1.1\r\nhost: {}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n", client.host(), text.len()).unwrap();
    // Taken after the one above, so that one is being served.
    client.get("/health");
    let leaving = spawn(move || service.leave());
    sleep(LOOK * 4);
    assert!(!leaving.is_finished(), "it waits for the request");
    asked.write_all(text.as_bytes()).unwrap();
    let mut answer = String::new();
    asked.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 201"), "{answer}");
    leaving.join().unwrap();
    assert!(git(&["log", "-1", "--format=%s"]).starts_with("ui: comment TST-T001"), "{}", git(&["log", "--oneline"]));
    assert!(git(&["show", "HEAD"]).contains("said at the last moment"));
}

#[test]
fn a_ticket_says_when_it_was_read() {
    let store = Store::new("read-at");
    let served = store.serve();
    let before = kit_base::Clock::system().now_ms;
    let answer = served.client.get("/api/projects/TST/tickets/TST-T001").json();
    assert!(answer["meta"]["cachedAt"].as_str().is_some_and(|at| at >= kit_base::iso_time::iso_string(before).as_str()), "{answer}");
}
