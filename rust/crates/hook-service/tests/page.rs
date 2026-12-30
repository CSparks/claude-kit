//! The kit's web page as the service serves it. A published copy that brings none leaves the port alone; one that does has it
//! at once when it takes over, while the service before it still ends its calls.

mod machine;

use std::fs;
use std::net::TcpListener;
use std::process::{Command, Stdio};

use hook_service::http;
use kit_base::published_link::point_at;
use machine::{Machine, PROGRAM, WAIT};
use serde_json::Value;

const EXE: &str = if cfg!(windows) { "hook-service.exe" } else { "hook-service" };
/// Longer than the test takes, and short enough that a replaced service ends soon after it.
const LINGER: &str = "20000";
const PAGE: &str = "<!doctype html><title>the kit's page</title>";

fn publish(machine: &Machine, name: &str, has_page: bool) -> String {
    let root = machine.publish(&format!("runtime/{name}"), &[(EXE, &fs::read(PROGRAM).unwrap())]);
    if has_page {
        machine.dir.write(&format!("runtime/{name}/web-page/index.html"), PAGE);
    }
    root
}

fn read(port: u16, path: &str) -> Option<String> {
    http::send(port, "GET", path, &[], "", WAIT).ok().filter(|(status, _)| *status == 200).map(|(_, text)| text)
}

/// The kit folder whose service has the page's port.
fn shown_by(port: u16) -> Option<String> {
    let answer: Value = serde_json::from_str(&read(port, "/api/resident")?).ok()?;
    answer["data"]["root"].as_str()?.rsplit(['/', '\\']).next().map(str::to_string)
}

#[test]
fn the_service_of_a_copy_with_a_page_serves_it_and_hands_it_to_the_next() {
    let port = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    let machine = Machine::new();
    let (home, runtime) = (machine.dir.path("home"), machine.dir.path("runtime"));
    let mut machine = machine.with("KIT_HOOKS_LINGER_MS", LINGER).with("KIT_SERVER_PORT", &port.to_string()).with("CLAUDE_HOME", &home).with("CLAUDE_KIT_RUNTIME", &runtime);
    let copies = [("aaa1111", false), ("bbb2222", true), ("ccc3333", true)].map(|(name, has_page)| publish(&machine, name, has_page));

    let mut command = Command::new(format!("{}/bin/{EXE}", copies[0]));
    command.args(["--root", &copies[0]]).env_clear().envs(machine.env().iter()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    machine.children.push(command.spawn().unwrap());
    machine.wait_for(|place| place.live());
    point_at(&copies[1]).unwrap();
    machine.wait_for(|_| shown_by(port).filter(|name| name == "bbb2222"));
    assert_eq!(read(port, "/questions").as_deref(), Some(PAGE));
    let lease: Value = serde_json::from_str(&fs::read_to_string(machine.dir.path("home/claude-kit-web/server.json")).unwrap()).unwrap();
    assert_eq!(lease["pid"].as_u64(), machine.place().read().map(|lease| lease.pid.into()), "the hook service itself has it");

    point_at(&copies[2]).unwrap();
    machine.wait_for(|_| shown_by(port).filter(|name| name == "ccc3333"));
    assert!(machine.children[0].try_wait().unwrap().is_none(), "the first one still ends its calls");
}
