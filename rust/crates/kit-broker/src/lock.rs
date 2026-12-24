//! Reading a broker's lock (scripts/broker/lock.mjs) and the process-alive probe. Taking, beating and releasing a
//! lock belong to the daemon, which stays JavaScript.

use serde_json::Value;

/// `os.hostname()`.
pub fn hostname() -> String {
    gethostname::gethostname().to_string_lossy().into_owned()
}

/// `process.kill(pid, 0)`: true when the process exists, one of another user included.
#[cfg(windows)]
pub fn pid_alive(pid: i64) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    if pid == 0 {
        return true;
    }
    let Ok(id) = u32::try_from(pid) else { return false };
    // SAFETY: the handle is checked before use and closed; `code` outlives the call that writes it.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if handle.is_null() {
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        let mut code = 0;
        let read = GetExitCodeProcess(handle, &mut code);
        CloseHandle(handle);
        read == 0 || code == STILL_ACTIVE as u32
    }
}

/// `process.kill(pid, 0)`: true when the process exists, one of another user included.
#[cfg(unix)]
pub fn pid_alive(pid: i64) -> bool {
    let Ok(id) = libc::pid_t::try_from(pid) else { return false };
    // SAFETY: signal 0 sends nothing; the call takes no pointer.
    let sent = unsafe { libc::kill(id, 0) };
    sent == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// The lock record, `None` when absent or half written.
pub fn read_lock(path: &str) -> Option<Value> {
    serde_json::from_str(&String::from_utf8_lossy(&std::fs::read(path).ok()?)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    #[test]
    fn this_process_is_alive_and_a_finished_one_is_not() {
        assert!(pid_alive(i64::from(std::process::id())));
        let mut child = std::process::Command::new("git").arg("--version").stdout(std::process::Stdio::null()).spawn().expect("git");
        let pid = i64::from(child.id());
        child.wait().expect("wait");
        drop(child);
        assert!(!pid_alive(pid));
        assert!(!pid_alive(-5_000_000_000));
    }

    #[test]
    fn a_torn_or_missing_lock_reads_as_none() {
        let dir = Scratch::new("lock");
        assert_eq!(read_lock(&dir.path("broker.lock")), None);
        assert_eq!(read_lock(&dir.write("broker.lock", r#"{"pid": 1"#)), None);
        let held = read_lock(&dir.write("broker.lock", r#"{"pid":7,"host":"h"}"#));
        assert_eq!(held.and_then(|h| h["pid"].as_i64()), Some(7));
    }
}
