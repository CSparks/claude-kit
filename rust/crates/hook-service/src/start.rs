//! Starts a service that outlives its starter.

use std::io;
use std::thread;
use std::time::{Duration, Instant};

use kit_base::detached::spawn_detached;
use kit_base::Env;

use crate::lease::Place;

const START_WAIT: Duration = Duration::from_secs(10);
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
    let program = std::env::current_exe()?;
    spawn_detached(&program.to_string_lossy(), root, env)?;
    let started = Instant::now();
    while started.elapsed() < START_WAIT {
        if place.live().is_some() {
            return Ok(());
        }
        thread::sleep(LOOK_EVERY);
    }
    Err(io::Error::other("no service answered in time"))
}
