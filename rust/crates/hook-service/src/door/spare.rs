//! The service's own hold on the door's port. The port stays open as long as the door or a service lives, so no other program
//! gets it when a door dies: what is sent meanwhile waits in the system's queue, and the next door, which takes the open port
//! from the service, answers it. On another system than Windows a port cannot be handed over yet, and nothing is held.

use std::io;
use std::net::TcpListener;
use std::sync::{Mutex, MutexGuard, PoisonError};

use kit_base::Env;

use super::{keep, port_of, post, share, SHARE};
use crate::lease::{Lease, Place};

/// Has a service take its hold on the port now. It answers with the port it holds, or with none.
pub const HOLD: &str = "/hold";
/// A lease can be unreadable for a moment while it is replaced.
const MOST_LOOKS_WITHOUT: u32 = 5;

/// The open port of the door or the service that `lease` names.
pub fn port_from(lease: &Lease) -> io::Result<TcpListener> {
    let answer = post(lease, &format!("{SHARE}{}", std::process::id()))?;
    share::take(answer["port"].as_str().ok_or_else(|| io::Error::other(answer["error"].as_str().unwrap_or("it gave no port").to_string()))?)
}

fn services(place: &Place) -> impl Iterator<Item = Lease> {
    place.read().into_iter().chain(place.earlier())
}

/// The door's `port` from a service that holds it.
pub fn port_of_service(place: &Place, port: u16) -> Option<TcpListener> {
    services(place).filter_map(|lease| port_from(&lease).ok()).find(|listener| listener.local_addr().is_ok_and(|own| own.port() == port))
}

/// Has the service hold the port of the door that runs; whether one holds `port`, so that no stranger has it.
pub fn is_held(place: &Place, port: u16) -> bool {
    services(place).any(|lease| post(&lease, HOLD).is_ok_and(|answer| answer["port"] == port))
}

struct Held {
    listener: TcpListener,
    /// The token of the door it was taken from.
    of: String,
}

#[derive(Default)]
struct State {
    held: Option<Held>,
    looks_without: u32,
}

#[derive(Default)]
pub struct Spare(Mutex<State>);

impl Spare {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn port(&self) -> Option<u16> {
        Some(self.state().held.as_ref()?.listener.local_addr().ok()?.port())
    }

    /// What `process` needs to open the held port too.
    pub fn give(&self, process: u32) -> io::Result<String> {
        let state = self.state();
        let held = state.held.as_ref().ok_or_else(|| io::Error::other("this service holds no port of a door"))?;
        share::give(&held.listener, process)
    }

    pub fn release(&self) {
        self.state().held = None;
    }

    /// Takes a hold on the port of the door that runs, unless it has it from that very one.
    pub fn take(&self, place: &Place, env: &Env) {
        let Some(door) = place.door().filter(|door| cfg!(windows) && door.port == port_of(env) && keep::runs(door)) else { return };
        if self.state().held.as_ref().is_some_and(|held| held.of == door.token) {
            return;
        }
        // Not under the lock: the door may ask this service meanwhile.
        if let Ok(listener) = port_from(&door) {
            self.state().held = Some(Held { listener, of: door.token });
        }
    }

    /// For the service, every second: has the door of the kit folder `root` started again when it died, and holds the port of
    /// the one that runs. The port of a door that ended by itself is let go.
    pub fn look(&self, place: &Place, root: &str, env: &Env) {
        if place.door().is_none_or(|door| door.port != port_of(env)) {
            let mut state = self.state();
            state.looks_without += 1;
            if state.looks_without >= MOST_LOOKS_WITHOUT {
                state.held = None;
            }
            return;
        }
        self.state().looks_without = 0;
        if keep::door(place, root, env) {
            self.take(place, env);
        } else {
            self.refuse_waiting();
        }
    }

    /// Closes what waits for a door that does not come: the call is refused at once instead of at its own limit.
    fn refuse_waiting(&self) {
        if let Some(held) = &self.state().held {
            while share::is_asked(&held.listener) && held.listener.accept().is_ok() {}
        }
    }
}
