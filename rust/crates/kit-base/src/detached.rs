//! Starting a program that outlives its starter.

use std::io;
use std::process::{Child, Command, Stdio};

use crate::Env;

#[cfg(unix)]
pub fn pass_on_nothing() {}

/// No program started after this inherits a handle this process was given. A shell between this process and its caller leaves
/// it more than its three pipes; a program that outlives it would hold them open, and the caller would wait for that one.
/// For a program at its start, while no other thread opens anything.
#[cfg(windows)]
pub fn pass_on_nothing() {
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
    /// Handles are multiples of four and small: a shell opens a few hundred.
    const LAST: usize = 1 << 16;
    const STEP: usize = 4;
    for handle in (STEP..LAST).step_by(STEP) {
        // SAFETY: the call takes any value; one that is no handle makes it fail and changes nothing.
        unsafe {
            SetHandleInformation(handle as _, HANDLE_FLAG_INHERIT, 0);
        }
    }
}

/// The program would inherit the starter's pipes and hold them open, and whoever reads them would wait for it.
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

/// Runs `program --root <root>` in `root` in the background, with no window, no pipes and no tie to this process.
pub fn spawn_detached(program: &str, root: &str, env: &Env) -> io::Result<()> {
    spawn_watched(program, root, &[], env).map(drop)
}

/// The same with more arguments, for a starter that looks whether the program ended and may end it.
pub fn spawn_watched(program: &str, root: &str, more: &[&str], env: &Env) -> io::Result<Child> {
    spawn_in(root, program, &[&["--root", root], more].concat(), env)
}

/// Runs `program` with these arguments in `dir`, as detached as [`spawn_detached`] does.
pub fn spawn_in(dir: &str, program: &str, args: &[&str], env: &Env) -> io::Result<Child> {
    let mut command = Command::new(program);
    command.args(args).current_dir(dir).env_clear().envs(env.iter());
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
    command.spawn()
}
