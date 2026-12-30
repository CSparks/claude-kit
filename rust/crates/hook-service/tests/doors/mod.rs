//! A machine of a test with a door port of its own, and the programs that would like to have that port.
#![allow(dead_code)]

use std::net::TcpListener;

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
pub const EVERY_ADDRESS: [u8; 4] = [0; 4];

/// Listens on `port` as a program that asks to share it (`SO_REUSEADDR`), if the system lets it.
#[cfg(windows)]
pub fn shared(address: [u8; 4], port: u16) -> Option<TcpListener> {
    use std::os::windows::io::FromRawSocket;
    use windows_sys::Win32::Networking::WinSock::{bind, listen, setsockopt, socket, AF_INET, IN_ADDR, IN_ADDR_0, SOCKADDR_IN, SOCK_STREAM, SOL_SOCKET, SO_REUSEADDR};
    let yes = 1i32;
    let address = IN_ADDR { S_un: IN_ADDR_0 { S_addr: u32::from_ne_bytes(address) } };
    let address = SOCKADDR_IN { sin_family: AF_INET, sin_port: port.to_be(), sin_addr: address, sin_zero: [0; 8] };
    // SAFETY: each structure outlives its call and is passed with its own size; the listener owns the socket.
    unsafe {
        let socket = socket(i32::from(AF_INET), SOCK_STREAM, 0);
        let listener = TcpListener::from_raw_socket(socket as _);
        assert_eq!(setsockopt(socket, SOL_SOCKET, SO_REUSEADDR, (&raw const yes).cast(), 4), 0);
        (bind(socket, (&raw const address).cast(), size_of::<SOCKADDR_IN>() as i32) == 0 && listen(socket, 8) == 0).then_some(listener)
    }
}
