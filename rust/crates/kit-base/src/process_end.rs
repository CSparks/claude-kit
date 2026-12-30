//! Ends one process that the caller knows by more than its number, which the system gives out again.

/// Asks process `pid` to end by itself. Windows has no way to ask a program without a window or a console: false there.
#[cfg(windows)]
pub fn ask(_pid: u32) -> bool {
    false
}

#[cfg(unix)]
pub fn ask(pid: u32) -> bool {
    sent(pid, libc::SIGTERM)
}

#[cfg(unix)]
fn sent(pid: u32, signal: i32) -> bool {
    // Zero and the negative numbers name groups of processes.
    let Some(id) = libc::pid_t::try_from(pid).ok().filter(|id| *id > 0) else { return false };
    // SAFETY: the call takes plain numbers.
    unsafe { libc::kill(id, signal) == 0 }
}

/// Ends process `pid` at once if `is_it` still says so. On Windows it is held open before that is asked, so its number cannot
/// be another's in between.
#[cfg(windows)]
pub fn end_if(pid: u32, is_it: impl FnOnce() -> bool) -> bool {
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};

    use crate::process_table::windows::Owned;

    const ENDED_BY_ANOTHER: u32 = 1;
    // SAFETY: plain numbers; the handle is checked.
    let Some(process) = Owned::new(unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) }) else { return false };
    // SAFETY: the handle is open for the length of the call.
    is_it() && unsafe { TerminateProcess(process.0, ENDED_BY_ANOTHER) } != 0
}

#[cfg(unix)]
pub fn end_if(pid: u32, is_it: impl FnOnce() -> bool) -> bool {
    is_it() && sent(pid, libc::SIGKILL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::start::hidden;
    use std::process::Stdio;

    #[test]
    fn a_process_ends_only_while_it_is_the_one_meant() {
        let program = if cfg!(windows) { format!(r"{}\System32\sort.exe", std::env::var("SystemRoot").unwrap()) } else { "cat".into() };
        let mut waits = hidden(&program).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        assert!(!end_if(waits.id(), || false) && waits.try_wait().unwrap().is_none());
        assert!(end_if(waits.id(), || true));
        assert!(!waits.wait().unwrap().success());
        assert!(!end_if(u32::MAX - 3, || true));
    }
}
