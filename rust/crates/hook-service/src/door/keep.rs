//! Who starts the door and the service again. Each looks after the other every second, so one that dies is back before most calls
//! notice; when both are gone, the next start of a session or the next prompt starts the door (`kit-hook door`).

use std::io;
use std::net::TcpStream;
use std::thread;
use std::time::{Duration, Instant};

use kit_base::Env;

use super::peer::holder;
use super::{port_of, DOOR};
use crate::lease::{Lease, Place};
use crate::start::program_of;
use crate::starts::begin;

const CONNECT_WAIT: Duration = Duration::from_secs(1);
const START_WAIT: Duration = Duration::from_secs(10);
const LOOK_EVERY: Duration = Duration::from_millis(20);

/// Whether anything takes connections on `port`. A program that is only slow does.
fn takes_calls(port: u16) -> bool {
    TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), CONNECT_WAIT).is_ok()
}

pub fn live_door(place: &Place) -> Option<Lease> {
    place.door().filter(Lease::answers)
}

/// Starts the door of the kit folder `root`. One that finds a door ends again, unless `more` has it take over.
pub fn begin_door(place: &Place, root: &str, more: &[&str], env: &Env) -> io::Result<()> {
    let program = program_of(root).ok_or_else(|| io::Error::other(format!("{root} holds no hook service")))?;
    place.create()?;
    begin(place, &program, root, &[&[DOOR], more].concat(), env).map(drop)
}

/// For the service: starts the door again when it died. One that ended by itself, or was never there, is not started.
pub fn door(place: &Place, root: &str, env: &Env) {
    if place.door().is_some_and(|door| !takes_calls(door.port)) {
        // The next look tries again, as often as the limit of the starts allows.
        let _ = begin_door(place, root, &[], env);
        let _ = await_door(place, env);
    }
}

/// For the door: the same for the service.
pub fn service(place: &Place, root: &str, env: &Env) {
    if !place.is_off() && place.read().is_some_and(|lease| !takes_calls(lease.port)) {
        if let Some(program) = program_of(root) {
            let started = begin(place, &program, root, &["--start"], env);
            let _ = started.and_then(|mut child| child.wait());
        }
    }
}

fn await_door(place: &Place, env: &Env) -> Result<(), Shut> {
    let started = Instant::now();
    while started.elapsed() < START_WAIT {
        if live_door(place).is_some() {
            return Ok(());
        }
        thread::sleep(LOOK_EVERY);
    }
    let port = port_of(env);
    Err(if takes_calls(port) { Shut::Taken(taken(port, "another program")) } else { Shut::Failed("the door did not start".into()) })
}

fn taken(port: u16, by: &str) -> String {
    format!("{by} has port {port} of this machine, which the checks of this kit listen on")
}

/// Why the door does not answer.
#[derive(Debug)]
pub enum Shut {
    /// Another program listens in its place, and Claude Code would believe what that one answers.
    Taken(String),
    /// Nothing listens there, so every tool call is refused.
    Failed(String),
}

/// Starts the door unless it answers, and waits until it does.
pub fn ensure(place: &Place, root: &str, env: &Env) -> Result<(), Shut> {
    if live_door(place).is_some() {
        return Ok(());
    }
    let port = port_of(env);
    if let Some(stranger) = holder(port).filter(|program| !program.is_a_door()) {
        return Err(Shut::Taken(taken(port, &stranger.path)));
    }
    begin_door(place, root, &[], env).map_err(|error| Shut::Failed(error.to_string()))?;
    await_door(place, env)
}
