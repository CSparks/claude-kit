//! One service from its start to its end.

use std::io;
use std::net::TcpListener;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use hook_core::Runner;
use kit_base::detached::spawn_detached;
use kit_base::{jspath, Env};

use crate::event::Host;
use crate::hooks::ported;
use crate::lease::{Lease, Place};
use crate::lifetime::{claude_runs, newer_runtime, program_in, Facts, Step, Timing, Watch};
use crate::meter::Meter;
use crate::proof;
use crate::server::Server;

/// How long open requests may take to end before the process does.
const DRAIN_TIME: Duration = Duration::from_secs(150);
const DRAIN_LOOK: Duration = Duration::from_millis(20);

fn drain(server: &Server) {
    let started = Instant::now();
    while server.leave() > 0 && started.elapsed() < DRAIN_TIME {
        thread::sleep(DRAIN_LOOK);
    }
}

/// Serves `root` until the lifetime rules end it. Returns at once when another service answers or is starting.
pub fn run(root: &str, env: &Env) -> io::Result<()> {
    let place = Place::of(env);
    if place.is_off() {
        return Ok(());
    }
    place.create()?;
    let Some(starting) = place.starting() else { return Ok(()) };
    if place.live().is_some() {
        return Ok(());
    }
    let root = jspath::realpath(root).ok_or_else(|| io::Error::other("the kit folder does not exist"))?;
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    let lease = Lease { pid: std::process::id(), port, token: proof::random()?, root: root.clone() };
    let host = Host { runner: Runner::new(ported()), machine: env.clone(), kit_root: root.clone(), meter: Meter::new(place.times()) };
    let server = Server::new(host, lease.token.clone(), port);
    let accepting = Arc::clone(&server);
    thread::Builder::new().name("accept".into()).spawn(move || accepting.accept(listener))?;
    place.write(&lease)?;
    drop(starting);
    kit_cache_watch::start(env, &root);

    let timing = Timing::of(env);
    let mut watch = Watch::default();
    loop {
        thread::sleep(timing.check);
        server.host.meter.times.flush();
        let facts = Facts {
            // A lease that names another service means that one took over.
            off: place.is_off() || place.read().is_some_and(|now| now != lease),
            newer: newer_runtime(&root),
            root: &root,
            abandoned: server.host.runner.abandoned(),
            quiet_for: server.quiet_for(),
            claude_runs: &|| claude_runs(&root, env),
        };
        let next = match watch.next(&facts, &timing, Instant::now()) {
            Step::Stay => continue,
            Step::End => None,
            Step::Replace(next) => Some(next),
        };
        place.remove_own(&lease);
        if let Some(next) = next {
            let program = std::env::current_exe()?;
            let program = program.to_str().and_then(jspath::realpath).unwrap_or_default();
            if let Some(program) = program_in(&next, &root, &program) {
                let _ = spawn_detached(&program, &next, env);
            }
        }
        drain(&server);
        server.host.meter.times.flush();
        return Ok(());
    }
}
