//! The page as the hook service serves it: when it does, on whose port, and how the next service gets it.

mod common;

use std::net::TcpListener;
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::{Client, Store, PAGE};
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

#[test]
fn a_ticket_says_when_it_was_read() {
    let store = Store::new("read-at");
    let served = store.serve();
    let before = kit_base::Clock::system().now_ms;
    let answer = served.client.get("/api/projects/TST/tickets/TST-T001").json();
    assert!(answer["meta"]["cachedAt"].as_str().is_some_and(|at| at >= kit_base::iso_time::iso_string(before).as_str()), "{answer}");
}
