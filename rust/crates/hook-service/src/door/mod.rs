//! The door: the resident program behind the hook lines of type `http` (wiring/claude-http.json). Claude Code posts each event to
//! it, and no program starts for a check. Such a line names one port for ever, while a service has a new one after every
//! publish, so the door holds the fixed port and asks whichever service has the lease, as `kit-hook` does: it waits for a slow
//! one, has a dead one started again, and has `hook-service --answer` judge what reaches none.
//!
//! ```text
//! POST /claude/<event>[/<part>/<of>]   the event as Claude Code writes it; answers what a hook line of Claude Code prints
//! GET  /health                         as the service has it, proved with the token of `door.json`
//! POST /share/<process id>             the open port for the service or the door that follows (needs the token)
//! POST /leave                          that door answers now (needs the token)
//! ```
//!
//! `/claude/SessionEnd` has nothing judged: the door forgets the session's environment ([`crate::sessions`]).
//!
//! A header of a hook line can hold only what Claude Code's own environment has, which every shell of a session reads too. So
//! an event carries no secret; the door asks the system which program sent it, and takes one from the Claude Code it has on
//! record alone ([`peer`]). On another system than Windows, Linux and macOS it cannot ask and refuses every event.
//!
//! A hook line cannot tell who answers it, so the port is kept from every other program: the service holds it open too
//! ([`spare`]), and an event that comes after a door's death waits for the next door. Another program gets the port only once the
//! door and every service that holds it have ended; one that does is believed until the next prompt, which is refused while it
//! is there. The door and the service look after each other ([`keep`]); a session's start sees to both ([`session`]).

pub mod keep;
pub mod peer;
pub mod program;
pub mod session;
mod share;
pub mod spare;

use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use hook_core::Event;
use kit_base::{jspath, Env};
use serde_json::{json, Value};

use crate::claude::{self, Part};
use crate::http::{self, Connection, Head, TOKEN_HEADER};
use crate::lease::{Lease, Place};
use crate::lifetime::{claude_runs, newer_runtime, Facts, Step, Timing, Watch};
use crate::proof::{self, is_nonce, proved, NONCE_HEADER};
use crate::server::{Counted, MOST_UNPROVED};
use crate::sessions;
use crate::start::TAKE_OVER;

/// The port the hook lines name. Below the ports the systems give out by themselves, so no other program gets it by chance.
pub const PORT: u16 = 28_457;
/// Another port, for a machine of a test.
pub const PORT_ENV: &str = "KIT_HOOKS_DOOR_PORT";
pub const DOOR: &str = "--door";
const CLAUDE: &str = "/claude/";
const SESSION_END: &str = "/claude/SessionEnd";
pub const SHARE: &str = "/share/";
const LEAVE: &str = "/leave";
const REQUEST_TIME: Duration = Duration::from_secs(10);
const ASK_TIME: Duration = Duration::from_secs(10);
const ACCEPT_PAUSE: Duration = Duration::from_millis(50);
const LOOK: Duration = Duration::from_secs(1);
const DRAIN_LOOK: Duration = Duration::from_millis(20);
/// Past the longest an event may take: a door that leaves answers those it has.
const DRAIN_TIME: Duration = Duration::from_secs(claude::LINE_TIMEOUT_S);

pub fn port_of(env: &Env) -> u16 {
    env.get(PORT_ENV).and_then(|text| text.parse().ok()).unwrap_or(PORT)
}

struct Door {
    place: Place,
    machine: Env,
    lease: Lease,
    /// The open port, until another door has it.
    port: Mutex<Option<TcpListener>>,
    open: Arc<AtomicUsize>,
    /// The connections of which it is not known yet whether they may ask anything.
    unproved: Arc<AtomicUsize>,
    /// Another door answers on the port.
    left: AtomicBool,
    last_event: Mutex<Instant>,
}

enum Asked {
    Health,
    Share(u32),
    Leave,
    Event(Event, Part),
    SessionEnd,
}

/// `<event>` or `<event>/<part>/<of>`.
fn event_of(path: &str) -> Option<(Event, Part)> {
    let (event, part) = path.split_once('/').map_or((path, Part::WHOLE), |(event, part)| (event, Part::parse(part).unwrap_or(Part::WHOLE)));
    Some((Event::parse(event)?, part))
}

/// Has the services end the wait of the call `id`, which nobody waits for any more.
fn stop(place: &Place, id: &str) {
    for lease in place.read().into_iter().chain(place.earlier()) {
        let _ = post(&lease, &format!("/cancel/{id}"));
    }
}

/// One proved answer to a request without a body, the one way a token is sent from here. The port of a lease may be another
/// program's by now, so whatever listens there first proves without the token that it is the one the lease names.
fn post(lease: &Lease, path: &str) -> io::Result<Value> {
    if !lease.is_proved() {
        return Err(io::Error::other(format!("process {} of the kit does not answer on port {}", lease.pid, lease.port)));
    }
    let nonce = proof::random()?;
    let headers = [(NONCE_HEADER, nonce.as_str()), (TOKEN_HEADER, lease.token.as_str())];
    let (_, text) = http::send(lease.port, "POST", path, &headers, "", ASK_TIME)?;
    proof::open(&lease.token, &nonce, &text).ok_or_else(|| io::Error::other("what answers there is not of the kit"))
}

impl Door {
    fn admit(&self, head: &Head) -> Result<Asked, u16> {
        let is_local = head.header("origin").is_empty() && head.header("host") == format!("127.0.0.1:{}", self.lease.port);
        if !is_local {
            return Err(403);
        }
        if let Some(path) = head.path.strip_prefix(CLAUDE).filter(|_| head.method == "POST") {
            // A page may send a plain form without asking; it may not send JSON.
            let is_json = head.header("content-type").to_ascii_lowercase().starts_with("application/json");
            let asked = if head.path == SESSION_END { Some(Asked::SessionEnd) } else { event_of(path).map(|(event, part)| Asked::Event(event, part)) };
            return asked.filter(|_| is_json).ok_or(403);
        }
        if !is_nonce(head.header(NONCE_HEADER)) {
            return Err(403);
        }
        if (head.method.as_str(), head.path.as_str()) == ("GET", "/health") {
            return Ok(Asked::Health);
        }
        if head.method != "POST" || !proof::is_same(head.header(TOKEN_HEADER), &self.lease.token) {
            return Err(403);
        }
        match head.path.strip_prefix(SHARE) {
            Some(process) => process.parse().map(Asked::Share).map_err(|_| 404),
            None if head.path == LEAVE => Ok(Asked::Leave),
            None => Err(404),
        }
    }

    fn port(&self) -> MutexGuard<'_, Option<TcpListener>> {
        self.port.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn give(&self, process: u32) -> io::Result<String> {
        share::give(self.port().as_ref().ok_or_else(|| io::Error::other("another door has the port"))?, process)
    }

    fn judge(&self, connection: &mut Connection, head: &Head, event: Event, part: Part) -> io::Result<()> {
        let raw = connection.body(head)?;
        *self.last_event.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
        let payload: Value = serde_json::from_str(&raw).unwrap_or_default();
        let call = payload["tool_use_id"].as_str().filter(|id| id.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte)));
        if let Some(call) = call.filter(|_| event == Event::PreToolUse) {
            let (place, call) = (self.place.clone(), call.to_string());
            connection.watch(move || stop(&place, &call))?;
        }
        let env = sessions::env_of(&self.place, &self.machine, payload["session_id"].as_str().unwrap_or(""));
        connection.reply(200, &claude::answer(event, part, &raw, &env).stdout)
    }

    fn end(&self, connection: &mut Connection, head: &Head) -> io::Result<()> {
        let payload: Value = serde_json::from_str(&connection.body(head)?).unwrap_or_default();
        sessions::forget(&self.place, payload["session_id"].as_str().unwrap_or(""));
        connection.reply(200, "")
    }

    fn serve(&self, stream: TcpStream, deadline: Instant, unproved: Counted) -> io::Result<()> {
        let from = stream.peer_addr()?.port();
        let mut connection = Connection::new(stream, deadline);
        let head = connection.head()?;
        let asked = self.admit(&head);
        if let Ok(Asked::Event(..) | Asked::SessionEnd) = asked {
            if let Err(why) = peer::may_send(&self.place, from, self.lease.port) {
                return connection.refuse(403, &why);
            }
            drop(unproved);
        }
        let answer = match asked {
            Err(status) => return connection.refuse(status, "refused"),
            Ok(Asked::Event(event, part)) => return self.judge(&mut connection, &head, event, part),
            Ok(Asked::SessionEnd) => return self.end(&mut connection, &head),
            Ok(Asked::Health) => json!({ "pid": self.lease.pid, "root": self.lease.root }),
            Ok(Asked::Share(process)) => self.give(process).map_or_else(|error| json!({ "error": error.to_string() }), |port| json!({ "port": port })),
            Ok(Asked::Leave) => {
                self.left.store(true, Ordering::SeqCst);
                json!({})
            }
        };
        connection.reply(200, &proved(&self.lease.token, head.header(NONCE_HEADER), &answer.to_string()))
    }

    /// Until another door answers on the port. What this one took before is answered all the same.
    fn accept(self: &Arc<Door>, listener: &TcpListener) {
        while !self.left.load(Ordering::SeqCst) {
            let Ok((stream, _)) = listener.accept() else {
                thread::sleep(ACCEPT_PAUSE);
                continue;
            };
            // Whoever fills this up has calls refused, and none let through.
            if self.unproved.load(Ordering::SeqCst) >= MOST_UNPROVED {
                continue;
            }
            let (door, deadline) = (Arc::clone(self), Instant::now() + REQUEST_TIME);
            let (open, unproved) = (Counted::new(&self.open), Counted::new(&self.unproved));
            let _ = thread::Builder::new().name("request".into()).spawn(move || {
                let _open = open;
                let _ = door.serve(stream, deadline, unproved);
            });
        }
    }

    fn step(&self, watch: &mut Watch, refused: Option<&str>, timing: &Timing) -> Step {
        let quiet_for = self.last_event.lock().unwrap_or_else(PoisonError::into_inner).elapsed();
        let facts = Facts {
            off: false,
            newer: newer_runtime(&self.lease.root).filter(|next| Some(next.as_str()) != refused),
            root: &self.lease.root,
            abandoned: 0,
            quiet_for,
            claude_runs: &|| claude_runs(&self.lease.root, &self.machine),
        };
        watch.next(&facts, timing, Instant::now())
    }

    /// Two doors that started at once both get the open port from the service; the one whose lease stands stays.
    fn is_replaced(&self) -> bool {
        self.left.load(Ordering::SeqCst) || self.place.door().is_some_and(|door| door != self.lease)
    }

    /// Until no session needs it or another door answers.
    fn stay(&self, accepting: &thread::JoinHandle<()>) {
        let timing = Timing::of(&self.machine);
        let (mut watch, mut looked, mut refused) = (Watch::default(), Instant::now(), None);
        while !self.is_replaced() {
            thread::sleep(LOOK.min(timing.check));
            if !std::fs::exists(self.place.dir()).unwrap_or(true) {
                // With its folder went every session it could serve.
                return;
            }
            keep::service(&self.place, &self.lease.root, &self.machine);
            if looked.elapsed() < timing.check {
                continue;
            }
            looked = Instant::now();
            match self.step(&mut watch, refused.as_deref(), &timing) {
                Step::Stay => {}
                Step::End => return self.place.remove_door(&self.lease),
                Step::Replace(next) => {
                    // A copy that has no door, or whose door does not come up, is not asked again.
                    let _ = keep::begin_door(&self.place, &next, &[TAKE_OVER], &self.machine);
                    refused = Some(next);
                }
            }
        }
        self.left.store(true, Ordering::SeqCst);
        // It waits for a connection: any one ends that, and those the next door gets are closed at once.
        while !accepting.is_finished() {
            drop(TcpStream::connect(("127.0.0.1", self.lease.port)));
            thread::sleep(DRAIN_LOOK);
        }
        // A port held to the end of the last call here would keep the next door from it, should the others die.
        *self.port() = None;
    }

    fn drain(&self) {
        let started = Instant::now();
        while self.open.load(Ordering::SeqCst) > 0 && started.elapsed() < DRAIN_TIME {
            thread::sleep(DRAIN_LOOK);
        }
    }
}

/// Opens the port, or takes it over: from the door of another copy when it is to, or from the service when the door died. `None`
/// when a door has it and keeps it.
fn open_port(place: &Place, root: &str, port: u16, take_over: bool) -> io::Result<Option<(TcpListener, Option<Lease>)>> {
    let error = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(listener) => return Ok(Some((listener, None))),
        Err(error) => error,
    };
    let Some(before) = keep::live_door(place, port) else {
        return Ok(Some((spare::port_of_service(place, port).ok_or(error)?, None)));
    };
    if before.root == root || !take_over {
        return Ok(None);
    }
    Ok(Some((spare::port_from(&before)?, Some(before))))
}

/// Serves as the door of the kit folder `root` until no session needs it. Returns at once when a door answers, unless it is to
/// `take_over` from the door of another folder.
pub fn run(root: &str, env: &Env, take_over: bool) -> io::Result<()> {
    let (place, port) = (Place::of(env), port_of(env));
    if !keep::belongs(&place, port, env) {
        return Err(io::Error::other(format!("a door on port {port} has no place in {}, which every session reads: only port {PORT} has", place.dir())));
    }
    place.create()?;
    let root = jspath::realpath(root).ok_or_else(|| io::Error::other("the kit folder does not exist"))?;
    let Some((listener, before)) = open_port(&place, &root, port, take_over)? else { return Ok(()) };
    let lease = Lease { pid: std::process::id(), port, token: proof::random()?, root };
    let (left, last_event, kept) = (AtomicBool::new(false), Mutex::new(Instant::now()), Mutex::new(Some(listener.try_clone()?)));
    let door = Arc::new(Door { place, machine: env.clone(), lease, port: kept, open: Arc::default(), unproved: Arc::default(), left, last_event });
    let accepting = Arc::clone(&door);
    let accepting = thread::Builder::new().name("accept".into()).spawn(move || accepting.accept(&listener))?;
    door.place.write_door(&door.lease)?;
    // At once, not at the service's next look: until then the port is open only as long as this door lives.
    spare::is_held(&door.place, port);
    if let Some(before) = before {
        // Both answer until then, so no event finds the port closed.
        let _ = post(&before, LEAVE);
    }
    door.stay(&accepting);
    door.drain();
    Ok(())
}
