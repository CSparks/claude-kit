//! Starts a service that outlives its starter, alone or beside the one it is to replace.

use std::io;
use std::thread;
use std::time::{Duration, Instant};

use kit_base::jspath::{self, Style};
use kit_base::Env;

use crate::lease::{Lease, Place};
use crate::lifetime::Timing;
use crate::starts::begin;

pub const TAKE_OVER: &str = "--take-over";
const PROGRAM: &str = if cfg!(windows) { "hook-service.exe" } else { "hook-service" };
const START_WAIT: Duration = Duration::from_secs(30);
const LOOK_EVERY: Duration = Duration::from_millis(25);

/// Starts one unless one answers already, and waits until one does.
pub fn start(root: &str, env: &Env) -> io::Result<()> {
    let place = Place::of(env);
    if place.is_off() {
        return Err(io::Error::other("it is switched off"));
    }
    if place.live().is_some() {
        return Ok(());
    }
    place.create()?;
    let mut child = begin(&place, &std::env::current_exe()?.to_string_lossy(), root, &[], env)?;
    let started = Instant::now();
    while started.elapsed() < START_WAIT {
        let ended = child.try_wait()?;
        if place.live().is_some() {
            return Ok(());
        }
        // One that ends well leaves the lease to another, which may still be on its way.
        if ended.is_some_and(|ended| !ended.success()) {
            let why = jspath::realpath(root).and_then(|root| place.refused(&root));
            return Err(io::Error::other(why.unwrap_or_else(|| "its program ended before it answered".to_string())));
        }
        thread::sleep(LOOK_EVERY);
    }
    Err(io::Error::other("no service answered in time"))
}

/// The program of the kit folder `root`.
pub fn program_of(root: &str) -> Option<String> {
    let program = jspath::join(Style::native(), &[root, "bin", PROGRAM]);
    std::fs::exists(&program).unwrap_or(false).then_some(program)
}

fn await_successor(place: &Place, root: &str, program: Option<&str>, env: &Env) -> Result<Lease, String> {
    let program = program.ok_or("it holds no hook service")?;
    let before = place.read();
    let mut child = begin(place, program, root, &[TAKE_OVER], env).map_err(|error| format!("its program did not start: {error}"))?;
    let (started, limit) = (Instant::now(), Timing::of(env).swap);
    loop {
        let ended = child.try_wait().ok().flatten();
        if let Some(now) = place.read().filter(|now| now.root == root && before.as_ref() != Some(now)) {
            return Ok(now);
        }
        if let Some(ended) = ended {
            return Err(place.refused(root).unwrap_or_else(|| format!("its program ended ({ended}) before it answered")));
        }
        if started.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("it did not answer within {} s", limit.as_secs()));
        }
        thread::sleep(LOOK_EVERY);
    }
}

/// Has `program` take the lease over for the kit folder `root` while the service that holds it goes on. When it does not, the
/// reason is kept in the service's folder and in the lease, where every session reads it.
pub fn swap(root: &str, program: Option<&str>, env: &Env) -> Result<Lease, String> {
    let place = Place::of(env);
    let root = jspath::realpath(root).ok_or("the kit folder does not exist")?;
    place.create().map_err(|error| error.to_string())?;
    place.forget_refusal();
    await_successor(&place, &root, program, env).inspect_err(|why| place.refuse(&root, why))
}

/// Puts a fresh service of `root` in the place of the one that runs, if any, and says which one answers from then on.
pub fn restart(root: &str, env: &Env) -> io::Result<()> {
    if Place::of(env).is_off() {
        return Err(io::Error::other("it is switched off"));
    }
    let program = program_of(root).or_else(|| std::env::current_exe().ok()?.to_str().map(str::to_string));
    let tell = |lease: &Lease| format!("the hook service of {} answers (process {})", jspath::basename(Style::native(), &lease.root), lease.pid);
    match swap(root, program.as_deref(), env) {
        Ok(lease) => println!("{}", tell(&lease)),
        Err(why) => {
            let still = Place::of(env).live().map_or_else(|| "no service answers".to_string(), |lease| tell(&lease));
            return Err(io::Error::other(format!("{} did not take over: {why}; {still}", jspath::basename(Style::native(), root))));
        }
    }
    Ok(())
}
