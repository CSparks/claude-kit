//! One service from its start to its end. A service is replaced without a gap: the new one proves itself on a port nobody
//! knows, then takes the lease in one step; the old one goes on for the calls that began with it, and ends.

use std::io;
use std::net::TcpListener;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use hook_core::Runner;
use kit_base::published_link::repair;
use kit_base::{jspath, Clock, Env};
use kit_store::hook_limits::EDIT_LIMIT_MS;

use crate::ahead::Ahead;
use crate::event::Host;
use crate::hooks::ported;
use crate::lease::{Lease, Place, Starting};
use crate::lifetime::{claude_runs, newer_runtime, Facts, Step, Timing, Watch};
use crate::meter::Meter;
use crate::page_port::PagePort as Page;
use crate::pause::Pauses;
use crate::proof;
use crate::self_check;
use crate::server::Server;
use crate::start::{program_of, swap};
use crate::starts::begin;

/// What an event may take past the limit of its slowest check: settling, recording and answering.
const ANSWER_TIME: Duration = Duration::from_secs(15);
/// How long open requests may take to end before the process does: an edit that waits for a build is one of them.
const DRAIN_TIME: Duration = Duration::from_millis(EDIT_LIMIT_MS as u64).saturating_add(ANSWER_TIME);
const DRAIN_LOOK: Duration = Duration::from_millis(20);
/// How often it looks whether another service took the lease.
const LEASE_LOOK: Duration = Duration::from_secs(1);
/// A lease can be unreadable for a moment while it is replaced.
const MOST_LOOKS_WITHOUT: u32 = 5;
const LOCK_LOOK: Duration = Duration::from_millis(50);

struct Service<'a> {
    place: Place,
    env: &'a Env,
    root: String,
    lease: Lease,
    server: Arc<Server>,
    timing: Timing,
}

impl Service<'_> {
    /// Opens a port and answers on it. Nobody knows it before the lease is written.
    fn open<'a>(place: Place, root: String, env: &'a Env) -> io::Result<Service<'a>> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let lease = Lease { pid: std::process::id(), port, token: proof::random()?, root: root.clone() };
        let ahead = Ahead::on(place.dir(), &root, env);
        let pauses = Pauses::on(&place.pauses(), Clock::system().now_ms);
        let meter = Meter::new(place.times());
        let (later, modes) = Default::default();
        let host = Host { runner: Runner::new(ported()), machine: env.clone(), kit_root: root.clone(), meter, ahead, later, modes, pauses };
        let server = Server::new(host, lease.token.clone(), port);
        let accepting = Arc::clone(&server);
        thread::Builder::new().name("accept".into()).spawn(move || accepting.accept(listener))?;
        Ok(Service { place, env, root, lease, server, timing: Timing::of(env) })
    }

    /// True when another service has the lease, or when it was gone at every one of the last looks: nobody finds this one then.
    fn is_replaced(&self, looks_without: &mut u32) -> bool {
        let now = self.place.read();
        *looks_without = if now.is_some() { 0 } else { *looks_without + 1 };
        now.map_or(*looks_without >= MOST_LOOKS_WITHOUT, |now| now != self.lease)
    }

    fn end(&self) {
        self.server.spare.release();
        let started = Instant::now();
        while self.server.leave() > 0 && started.elapsed() < DRAIN_TIME {
            thread::sleep(DRAIN_LOOK);
        }
        self.server.host.meter.times.flush();
    }

    /// Goes on for the calls that began here: the client sends the end of a call where it sent its start.
    fn linger(&self) {
        let replaced = Instant::now();
        while replaced.elapsed() < self.timing.linger && !self.place.is_off() {
            thread::sleep(LEASE_LOOK.min(self.timing.linger));
        }
    }

    fn step(&self, watch: &mut Watch, page: Option<&Page>) -> Step {
        let quiet_for = self.server.quiet_for();
        repair(&self.root);
        let facts = Facts {
            off: self.place.is_off(),
            newer: newer_runtime(&self.root).filter(|next| self.place.refused(next).is_none()),
            root: &self.root,
            abandoned: self.server.host.runner.abandoned(),
            quiet_for: page.and_then(Page::quiet_for).map_or(quiet_for, |page| page.min(quiet_for)),
            claude_runs: &|| claude_runs(&self.root, self.env),
        };
        match watch.next(&facts, &self.timing, Instant::now()) {
            Step::Replace(next) if self.place.refused(&next).is_some() => Step::Stay,
            step => step,
        }
    }

    /// Until the lifetime rules end it or another service has the lease.
    fn serve(&self) {
        self.server.spare.take(&self.place, self.env);
        let database = kit_cache_watch::start(self.env, &self.root);
        self.server.host.ahead.start(Clock::system().now_ms);
        let mut page = Page::of(self.env, &self.root);
        let (mut watch, mut looked) = (Watch::default(), Instant::now());
        let mut looks_without = 0;
        while !self.is_replaced(&mut looks_without) {
            thread::sleep(LEASE_LOOK.min(self.timing.check));
            self.server.host.ahead.look(Clock::system().now_ms);
            self.server.spare.look(&self.place, &self.root, self.env);
            if let Some(page) = &mut page {
                page.look();
            }
            if looked.elapsed() < self.timing.check {
                continue;
            }
            looked = Instant::now();
            self.server.host.meter.times.flush();
            match self.step(&mut watch, page.as_ref()) {
                Step::Stay => {}
                Step::End => {
                    self.place.remove_own(&self.lease);
                    page.into_iter().for_each(Page::leave);
                    return self.end();
                }
                // Another took the lease since the look above, as a publish's own restart does: nothing is left to hand over.
                Step::Replace(_) if self.place.read().is_some_and(|now| now != self.lease) => {}
                Step::Replace(next) => {
                    // The program is named by the copy's folder: the path this process was started by may run through
                    // `current`, which leads to the next copy by now. A checkout holds none there and starts its own again.
                    let program = program_of(&next).or_else(|| own_program().ok().filter(|_| next == self.root));
                    // A refusal is kept where the sessions and the next look find it.
                    let _ = swap(&next, program.as_deref(), self.env);
                }
            }
        }
        page.into_iter().for_each(Page::leave);
        database.stop();
        self.linger();
        self.end();
    }
}

/// The right to start, `None` when another service has it. One that is to take over waits for it.
fn my_turn(place: &Place, take_over: bool, limit: Duration) -> Option<Starting> {
    let asked = Instant::now();
    loop {
        let turn = place.starting();
        if turn.is_some() || !take_over || asked.elapsed() >= limit {
            return turn;
        }
        thread::sleep(LOCK_LOOK);
    }
}

fn own_program() -> io::Result<String> {
    Ok(std::env::current_exe()?.to_string_lossy().into_owned())
}

/// A copy serves only once it has proved itself, however it was started; a program that did so before is not asked again.
fn prove(service: &Service, program: &str) -> Result<(), String> {
    self_check::check(&service.lease, &service.place.check_dir(), service.env).inspect_err(|why| service.place.record_refusal(&service.root, why))?;
    service.server.host.meter.times.forget();
    service.place.record_proof(&service.root, program);
    Ok(())
}

/// In the place of a copy that cannot serve, the one that proved itself last serves, when it is there.
fn hand_over(place: &Place, root: &str, why: String, env: &Env) -> io::Result<()> {
    let last = place.proved().filter(|(proved, _)| proved != root).ok_or_else(|| io::Error::other(why))?;
    begin(place, &last.1, &last.0, &[], env).map(drop)
}

/// Serves `root`. Returns at once when another service answers or is starting, unless it is to `take_over` from that one:
/// then it proves itself anew, and fails when it cannot.
pub fn run(root: &str, env: &Env, take_over: bool) -> io::Result<()> {
    let place = Place::of(env);
    if place.is_off() {
        return Ok(());
    }
    place.create()?;
    let root = jspath::realpath(root).ok_or_else(|| io::Error::other("the kit folder does not exist"))?;
    let before = place.read();
    // Whoever started this one ends it at the first limit.
    let Some(starting) = my_turn(&place, take_over, Timing::of(env).swap * 2) else { return Ok(()) };
    let now = place.read();
    let is_done = if take_over { now != before && now.is_some_and(|now| now.root == root) } else { place.live().is_some() };
    if is_done {
        return Ok(());
    }
    let program = own_program()?;
    if let Some(why) = place.refused(&root).filter(|_| !take_over) {
        drop(starting);
        return hand_over(&place, &root, why, env);
    }
    let is_proved = !take_over && place.proved().is_some_and(|proved| proved == (root.clone(), program.clone()));
    let service = Service::open(place, root, env)?;
    if !is_proved {
        if let Err(why) = prove(&service, &program) {
            drop(starting);
            return if take_over { Err(io::Error::other(why)) } else { hand_over(&service.place, &service.root, why, env) };
        }
    }
    service.place.write(&service.lease, service.timing.linger)?;
    drop(starting);
    repair(&service.root);
    service.serve();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kit_store::hook_limits::{hook_limit_ms, LONG_LIMIT_MS};

    #[test]
    fn a_leaving_service_outlives_the_longest_check_of_an_event() {
        let edit = hook_limit_ms("holder-beat.mjs", &Env::empty(false));
        assert!(edit >= LONG_LIMIT_MS);
        assert_eq!(DRAIN_TIME, Duration::from_secs(270));
        assert!(DRAIN_TIME >= Duration::from_millis(edit as u64) + Duration::from_secs(10));
    }
}
