//! The one place the kit's programs are started from. Windows opens a console window for a console program whose starter has
//! no console and does not say otherwise, so a program is either [`hidden`] or shares the console this process has
//! ([`in_this_console`]). `tests/starts.rs` fails on a program started another way.

use std::ffi::OsStr;
use std::process::Command;

/// A program that runs in the background, with a console of its own that has no window.
pub fn hidden(program: impl AsRef<OsStr>) -> Command {
    hidden_with(program, 0)
}

/// The same with more creation flags of Windows; other systems have none. `Command::creation_flags` would replace the one
/// that keeps the window away.
pub fn hidden_with(program: impl AsRef<OsStr>, flags: u32) -> Command {
    windows::flagged(program, windows::NO_WINDOW | flags)
}

/// A program that takes this process's place in its terminal: it writes there and an interrupt reaches it. Without a console
/// to share it is [`hidden`].
pub fn in_this_console(program: impl AsRef<OsStr>) -> Command {
    in_this_console_with(program, 0)
}

/// The same with more creation flags.
pub fn in_this_console_with(program: impl AsRef<OsStr>, flags: u32) -> Command {
    let kept_away = if windows::has_console() { 0 } else { windows::NO_WINDOW };
    windows::flagged(program, kept_away | flags)
}

#[cfg(windows)]
mod windows {
    use std::os::windows::process::CommandExt;

    use windows_sys::Win32::System::Console::GetConsoleCP;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    use super::*;

    pub const NO_WINDOW: u32 = CREATE_NO_WINDOW;

    pub fn has_console() -> bool {
        // SAFETY: the call takes nothing and answers 0 for a process without a console.
        unsafe { GetConsoleCP() != 0 }
    }

    pub fn flagged(program: impl AsRef<OsStr>, flags: u32) -> Command {
        let mut command = Command::new(program);
        command.creation_flags(flags);
        command
    }
}

#[cfg(not(windows))]
mod windows {
    use super::*;

    pub const NO_WINDOW: u32 = 0;

    pub fn has_console() -> bool {
        true
    }

    pub fn flagged(program: impl AsRef<OsStr>, _flags: u32) -> Command {
        Command::new(program)
    }
}
