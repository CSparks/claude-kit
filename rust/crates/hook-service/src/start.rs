//! Starts a service that outlives its starter.

use std::io;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use kit_base::Env;

use crate::lease::Place;

const START_WAIT: Duration = Duration::from_secs(10);
const LOOK_EVERY: Duration = Duration::from_millis(25);

/// The service would inherit the starter's pipes and hold them open, and whoever reads them would wait for it.
#[cfg(windows)]
fn keep_own_pipes() {
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: both calls take any value; one that is no handle makes them fail and changes nothing.
        unsafe {
            SetHandleInformation(GetStdHandle(which), HANDLE_FLAG_INHERIT, 0);
        }
    }
}

/// Runs `program` for `root` in the background, with no window, no pipes and no tie to this process.
pub fn spawn_detached(program: &str, root: &str, env: &Env) -> io::Result<()> {
    let mut command = Command::new(program);
    command.args(["--root", root]).current_dir(root).env_clear().envs(env.iter());
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
        keep_own_pipes();
    }
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command.spawn().map(drop)
}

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
