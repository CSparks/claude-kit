//! The CPU priority a build runs at: below normal, and lowest while a game runs. A priority given at the start holds for
//! everything the program starts, so the whole build has it.

use std::process::{Child, Command};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    BelowNormal,
    Lowest,
}

#[cfg(windows)]
mod windows {
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;

    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetPriorityClass, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS,
        REALTIME_PRIORITY_CLASS,
    };

    use super::*;

    fn class(level: Level) -> u32 {
        match level {
            Level::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS,
            Level::Lowest => IDLE_PRIORITY_CLASS,
        }
    }

    fn own_class() -> u32 {
        // SAFETY: the handle of this process needs no closing.
        unsafe { GetPriorityClass(GetCurrentProcess()) }
    }

    /// This process's priority as Node numbers it: 0 is normal, more is lower.
    pub fn own_number() -> i32 {
        match own_class() {
            IDLE_PRIORITY_CLASS => 19,
            BELOW_NORMAL_PRIORITY_CLASS => 10,
            ABOVE_NORMAL_PRIORITY_CLASS => -7,
            HIGH_PRIORITY_CLASS => -14,
            REALTIME_PRIORITY_CLASS => -20,
            _ => 0,
        }
    }

    fn number(level: Level) -> i32 {
        match level {
            Level::BelowNormal => 10,
            Level::Lowest => 19,
        }
    }

    /// Never raises: a process below normal passes its own level on.
    pub fn start_at(command: &mut Command, level: Level) {
        if number(level) > own_number() {
            command.creation_flags(class(level));
        }
    }

    pub fn lower(child: &Child, level: Level) {
        // SAFETY: the child's handle is open for as long as the child is held.
        unsafe { SetPriorityClass(child.as_raw_handle(), class(level)) };
    }
}

#[cfg(windows)]
pub use windows::{lower, own_number, start_at};

#[cfg(not(windows))]
pub fn own_number() -> i32 {
    0
}

#[cfg(not(windows))]
pub fn start_at(_command: &mut Command, _level: Level) {}

#[cfg(not(windows))]
pub fn lower(_child: &Child, _level: Level) {}
