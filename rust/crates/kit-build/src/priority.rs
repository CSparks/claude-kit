//! The CPU priority a build runs at: below normal, and lowest while a game runs. A priority given at the start holds for
//! everything the program starts, so the whole build has it.

use std::process::Child;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    BelowNormal,
    Lowest,
}

#[cfg(windows)]
mod windows {
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetPriorityClass, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS,
        NORMAL_PRIORITY_CLASS, REALTIME_PRIORITY_CLASS,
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

    /// Puts this process at the priority Node gives a number, `os.setPriority`.
    pub fn take(number: i32) {
        let class = match number {
            i32::MIN..-14 => REALTIME_PRIORITY_CLASS,
            -14..-7 => HIGH_PRIORITY_CLASS,
            -7..0 => ABOVE_NORMAL_PRIORITY_CLASS,
            0..10 => NORMAL_PRIORITY_CLASS,
            10..19 => BELOW_NORMAL_PRIORITY_CLASS,
            19.. => IDLE_PRIORITY_CLASS,
        };
        // SAFETY: the handle of this process needs no closing. A refusal leaves the priority as it is.
        unsafe { SetPriorityClass(GetCurrentProcess(), class) };
    }

    fn number(level: Level) -> i32 {
        match level {
            Level::BelowNormal => 10,
            Level::Lowest => 19,
        }
    }

    /// The creation flags of a program that runs at `level`. Never raises: a process below normal passes its own level on.
    pub fn start_flags(level: Level) -> u32 {
        if number(level) > own_number() { class(level) } else { 0 }
    }

    pub fn lower(child: &Child, level: Level) {
        // SAFETY: the child's handle is open for as long as the child is held.
        unsafe { SetPriorityClass(child.as_raw_handle(), class(level)) };
    }
}

#[cfg(windows)]
pub use windows::{lower, own_number, start_flags, take};

#[cfg(not(windows))]
pub fn take(_number: i32) {}

#[cfg(not(windows))]
pub fn own_number() -> i32 {
    0
}

#[cfg(not(windows))]
pub fn start_flags(_level: Level) -> u32 {
    0
}

#[cfg(not(windows))]
pub fn lower(_child: &Child, _level: Level) {}
