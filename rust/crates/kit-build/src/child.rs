//! Starting cargo and waiting for it. An interrupt from the console reaches cargo itself; this process then waits for cargo
//! to end and passes its exit code on.

use std::process::{Child, ExitStatus, Stdio};

use kit_base::start::in_this_console_with;
use kit_base::Env;

use crate::priority::{start_flags, Level};
use crate::waiting::not_built;

/// Where a program's output goes.
pub enum Output {
    /// To this command's own streams.
    Inherit,
    /// The error stream into this one, which is read on its way to this command's own.
    Errors(Stdio),
    /// Both into a file.
    File(std::fs::File),
}

/// The program, `None` with the reason said when it cannot start.
pub fn start(program: &str, args: &[String], env: &Env, level: Option<Level>, output: Output) -> Option<Child> {
    let mut command = in_this_console_with(program, level.map_or(0, start_flags));
    command.args(args).env_clear().envs(env.iter());
    match output {
        Output::Inherit => {}
        Output::Errors(stream) => {
            command.stderr(stream);
        }
        Output::File(file) => {
            command.stdin(Stdio::null());
            if let Ok(twin) = file.try_clone() {
                command.stderr(twin);
            }
            command.stdout(file);
        }
    }
    interrupts::pass_to_child();
    match command.spawn() {
        Ok(child) => {
            env.count_start();
            Some(child)
        }
        Err(error) => {
            eprintln!("{}", not_built(&format!("could not start {program}: {error}")));
            None
        }
    }
}

/// The exit code as this command's own; 1 for a program a signal ended.
pub fn exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}

/// From now on an interrupt ends the program this process waits for, and not this process.
pub fn outlive_interrupts() {
    interrupts::pass_to_child();
}

/// Whether the console interrupted this command since its first program started.
pub fn is_interrupted() -> bool {
    interrupts::came()
}

#[cfg(windows)]
mod interrupts {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Once;

    use windows_sys::Win32::System::Console::{SetConsoleCtrlHandler, CTRL_BREAK_EVENT, CTRL_C_EVENT};

    static CAME: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn stays(event: u32) -> i32 {
        let is_interrupt = event == CTRL_C_EVENT || event == CTRL_BREAK_EVENT;
        CAME.fetch_or(is_interrupt, Ordering::Relaxed);
        i32::from(is_interrupt)
    }

    pub fn came() -> bool {
        CAME.load(Ordering::Relaxed)
    }

    /// From the first program on, an interrupt no longer ends this process.
    pub fn pass_to_child() {
        static SET: Once = Once::new();
        // SAFETY: the handler only compares a number and sets a flag, and lives as long as the process.
        SET.call_once(|| unsafe {
            SetConsoleCtrlHandler(Some(stays), 1);
        });
    }
}

#[cfg(not(windows))]
mod interrupts {
    pub fn pass_to_child() {}

    /// An interrupt ends this process there.
    pub fn came() -> bool {
        false
    }
}
