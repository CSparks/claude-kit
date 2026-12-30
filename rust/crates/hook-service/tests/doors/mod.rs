//! A machine of a test with a door port of its own, and the programs that would like to have that port.
#![allow(dead_code)]

#[cfg(windows)]
mod sharing;

use std::net::TcpListener;

#[cfg(windows)]
pub use sharing::shared;

#[cfg(windows)]
use hook_service::door::peer::record;
use hook_service::door::{DOOR, PORT_ENV};
use hook_service::lease::Lease;
use hook_service::start::TAKE_OVER;
use serde_json::json;

use crate::machine::Machine;

pub const JSON: (&str, &str) = ("content-type", "application/json");

/// A machine with no Claude Code on record.
pub fn strict_machine() -> (Machine, u16) {
    let port = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    (Machine::new().with(PORT_ENV, &port.to_string()), port)
}

/// One that has this test on record as Claude Code.
pub fn machine() -> (Machine, u16) {
    let (machine, port) = strict_machine();
    #[cfg(windows)]
    record(&machine.place(), std::process::id()).unwrap();
    (machine, port)
}

/// Starts the door of a copy, which needs no service: it has one started.
pub fn open_door(machine: &mut Machine, root: &str) -> Lease {
    let child = machine.command(root).args([DOOR, TAKE_OVER]).spawn().unwrap();
    let process = child.id();
    machine.children.push(child);
    machine.wait_for(|place| place.door().filter(|door| door.pid == process))
}

pub fn event(machine: &Machine, script: &str) -> String {
    let input = json!({ "script": script });
    json!({ "hook_event_name": "PreToolUse", "session_id": "one", "cwd": machine.dir.path("repo"), "tool_name": "Workflow", "tool_use_id": "toolu_1", "tool_input": input }).to_string()
}

pub const LOOPBACK: [u8; 4] = [127, 0, 0, 1];
