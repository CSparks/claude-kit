//! Who starts the door and the service again. Each looks after the other every second, so one that dies is back before most calls
//! notice; when both are gone, the next start of a session or the next prompt starts the door (`kit-hook door`).

use std::io;
use std::net::TcpStream;
use std::thread;
use std::time::{Duration, Instant};

use kit_base::Env;

use super::peer::holder;
use super::{port_of, DOOR, PORT};
use crate::lease::{Lease, Place, DIR_ENV};
use crate::start::program_of;
use crate::starts::begin;

const CONNECT_WAIT: Duration = Duration::from_secs(1);
const START_WAIT: Duration = Duration::from_secs(10);
const LOOK_EVERY: Duration = Duration::from_millis(20);

/// Whether anything takes connections on `port`. A program that is only slow does.
fn takes_calls(port: u16) -> bool {
    TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), CONNECT_WAIT).is_ok()
}

/// Whether the process of the door `lease` lives. Its port tells nothing: a service holds that open too.
#[cfg(windows)]
pub fn runs(lease: &Lease) -> bool {
    kit_base::command_lines::runs_with(lease.pid, DOOR)
}

#[cfg(unix)]
pub fn runs(lease: &Lease) -> bool {
    takes_calls(lease.port)
}

/// The door that answers on `port`, the one the hook lines name. A lease of another port is none of theirs.
pub fn live_door(place: &Place, port: u16) -> Option<Lease> {
    place.door().filter(|door| door.port == port && runs(door) && door.answers())
}

/// Whether a door on `port` may have its lease in `place`: one on a port of a test would mislead every session of the machine
/// from the folder they all read.
pub fn belongs(place: &Place, port: u16, env: &Env) -> bool {
    let mut plain = env.clone();
    plain.remove(DIR_ENV);
    plain.remove("CLAUDE_HOME");
    let written = |place: &Place| place.dir().replace('\\', "/").trim_end_matches('/').to_lowercase();
    port == PORT || written(place) != written(&Place::of(&plain))
}

/// Starts the door of the kit folder `root`. One that finds a door ends again, unless `more` has it take over.
pub fn begin_door(place: &Place, root: &str, more: &[&str], env: &Env) -> io::Result<()> {
    let program = program_of(root).ok_or_else(|| io::Error::other(format!("{root} holds no hook service")))?;
    place.create()?;
    begin(place, &program, root, &[&[DOOR], more].concat(), env).map(drop)
}

/// For the service: starts the door again when it died; false when none comes up. One that ended by itself, or was never there,
/// is not started. The next look tries again, as often as the limit of the starts allows.
pub fn door(place: &Place, root: &str, env: &Env) -> bool {
    let port = port_of(env);
    let is_dead = place.door().is_some_and(|door| door.port == port && !runs(&door));
    !is_dead || (begin_door(place, root, &[], env).is_ok() && comes_up(place, port))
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

pub fn comes_up(place: &Place, port: u16) -> bool {
    let started = Instant::now();
    while started.elapsed() < START_WAIT {
        if live_door(place, port).is_some() {
            return true;
        }
        thread::sleep(LOOK_EVERY);
    }
    false
}

/// Why the door does not answer.
#[derive(Debug)]
pub enum Shut {
    /// Another program listens in its place, and Claude Code would believe what that one answers.
    Taken(String),
    /// Nothing listens there, so every tool call is refused.
    Failed(String),
}

impl Shut {
    /// No door answers on `port` because of `why`: what does listen there and is no service holding it is a stranger.
    pub fn at(place: &Place, port: u16, why: String) -> Shut {
        if takes_calls(port) && !super::spare::is_held(place, port) { Shut::taken(port, "another program") } else { Shut::Failed(why) }
    }

    fn taken(port: u16, by: &str) -> Shut {
        Shut::Taken(format!("{by} has port {port} of this machine, which the checks of this kit listen on"))
    }
}

/// Starts the door unless it answers, and waits until it does.
pub fn ensure(place: &Place, root: &str, env: &Env) -> Result<(), Shut> {
    let port = port_of(env);
    if live_door(place, port).is_some() {
        return Ok(());
    }
    // Of a port that was handed on the system may name the process that opened it first, though that has ended.
    if let Some(stranger) = holder(port).filter(|program| !program.is_a_door() && !super::spare::is_held(place, port)) {
        return Err(Shut::taken(port, &stranger.path));
    }
    let why = match begin_door(place, root, &[], env) {
        // What listens there may be a door another session is starting.
        Err(error) if !takes_calls(port) => return Err(Shut::Failed(error.to_string())),
        Err(error) => error.to_string(),
        Ok(()) => "the door did not start".to_string(),
    };
    if comes_up(place, port) { Ok(()) } else { Err(Shut::at(place, port, why)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;
    use std::net::TcpListener;

    fn free_port() -> u16 {
        TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port()
    }

    #[test]
    fn a_stranger_at_the_port_is_told_from_an_empty_port_when_no_door_can_start() {
        let dir = TempDir::new("keep");
        for address in ["127.0.0.1", "0.0.0.0"] {
            let port = free_port();
            let env = Env::from_pairs([(DIR_ENV, dir.path("service").as_str()), (super::super::PORT_ENV, &port.to_string())]);
            let asked = || ensure(&Place::of(&env), &dir.path("no kit"), &env).unwrap_err();
            assert!(matches!(asked(), Shut::Failed(why) if why.contains("holds no hook service")));
            let _stranger = TcpListener::bind((address, port)).unwrap();
            assert!(matches!(asked(), Shut::Taken(_)), "{address}");
        }
    }

    #[test]
    fn a_lease_of_another_port_is_no_door_of_this_one() {
        let dir = TempDir::new("keep");
        let place = Place::of(&Env::from_pairs([(DIR_ENV, dir.path("service").as_str())]));
        place.create().unwrap();
        let lease = Lease { pid: 1, port: free_port(), token: "t".into(), root: "r".into() };
        place.write_door(&lease).unwrap();
        assert!(place.door().is_some() && live_door(&place, PORT).is_none());
    }

    #[test]
    fn only_the_door_the_hook_lines_name_has_its_lease_in_the_folder_of_every_session() {
        let everyones = Env::from_pairs([("HOME", "/home/ann"), ("USERPROFILE", "/home/ann")]);
        let named = Env::from_pairs([("HOME", "/home/ann"), ("USERPROFILE", "/home/ann"), (DIR_ENV, Place::of(&everyones).dir())]);
        let own = Env::from_pairs([("HOME", "/home/ann"), ("USERPROFILE", "/home/ann"), (DIR_ENV, "/tmp/trial")]);
        for (env, port, is_right) in [(&everyones, PORT, true), (&everyones, 5000, false), (&named, 5000, false), (&own, 5000, true)] {
            assert_eq!(belongs(&Place::of(env), port, env), is_right, "{} {port}", Place::of(env).dir());
        }
    }
}
