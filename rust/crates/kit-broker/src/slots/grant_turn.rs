//! The turn to take cores: one process of the machine at a time reads the holds, decides and writes its own.
//!
//! The turn is the file `grant.lock` of the slot folder, open and shared with nobody. The system closes it when its process
//! ends, however that ends, so none is ever left behind. The runner under scripts/broker takes the same one (`grantTurn` in
//! build-slot-store.mjs). What was read before the turn came may be out of date: read it again.

use std::fs::File;
use std::io;
use std::thread;
use std::time::{Duration, Instant};

use kit_base::jspath::{self, Style};

const LOCK: &str = "grant.lock";
const RETRY: Duration = Duration::from_millis(5);
/// How long a build that could start waits for the turn before it looks at the queue again.
pub const TURN_WAIT: Duration = Duration::from_secs(2);

/// Letting go of it gives the turn back.
#[derive(Debug)]
pub struct GrantTurn(#[allow(dead_code)] File);

#[cfg(windows)]
fn open(path: &str) -> io::Result<Option<File>> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION};
    // A scanner that looks at the file answers "access denied" for a moment.
    let is_taken = |error: &io::Error| [ERROR_SHARING_VIOLATION, ERROR_ACCESS_DENIED].iter().any(|code| error.raw_os_error() == Some(*code as i32));
    match std::fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(path) {
        Err(error) if is_taken(&error) => Ok(None),
        opened => opened.map(Some),
    }
}

#[cfg(not(windows))]
fn open(path: &str) -> io::Result<Option<File>> {
    let file = std::fs::OpenOptions::new().write(true).create(true).truncate(false).open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

impl GrantTurn {
    /// The turn in the slot folder `dir`, `None` when others keep it for all of `wait`.
    pub fn take(dir: &str, wait: Duration) -> io::Result<Option<GrantTurn>> {
        let path = jspath::join(Style::native(), &[dir, LOCK]);
        let end = Instant::now() + wait;
        loop {
            if let Some(file) = open(&path)? {
                return Ok(Some(GrantTurn(file)));
            }
            if Instant::now() >= end {
                return Ok(None);
            }
            thread::sleep(RETRY);
        }
    }
}
