//! Which program is at the other end of a connection of this machine, read from the system itself: nothing the program says of
//! itself counts. An event is taken from Claude Code as it was recorded when it started `kit-hook door`: that very process, or
//! another run of the same file.
//!
//! This keeps out another user's program, a stray program or a web page of this machine, and whoever guesses. A program of the
//! same user can rewrite the hook lines themselves, so nothing here is meant to stop it.

use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

use serde_json::{json, Value};

use crate::files::{read_object, replace};
use crate::lease::Place;

pub use of_system::holder;

/// How the name of Claude Code's own program starts, also after an update has renamed the running one.
const CLAUDE_CODE: &str = "claude";
/// The name of the program that has the door.
const DOOR: &str = "hook-service";
const KEPT_FOR: Duration = Duration::from_secs(14 * 24 * 60 * 60);

/// A running program, as the system has it.
#[derive(Clone, Debug)]
pub struct Program {
    pub pid: u32,
    /// When it started: a process number is given out again.
    pub started: u64,
    pub path: String,
    pub is_of_this_user: bool,
}

impl Program {
    fn name(&self) -> String {
        Path::new(&self.path).file_stem().unwrap_or_default().to_string_lossy().to_lowercase()
    }

    pub fn is_a_door(&self) -> bool {
        self.is_of_this_user && self.name() == DOOR
    }

    fn record(&self) -> Value {
        json!({ "pid": self.pid, "started": self.started.to_string(), "path": self.path })
    }

    fn is_recorded(&self, records: &[Value]) -> bool {
        let own = self.record();
        records.iter().any(|record| record["pid"] == own["pid"] && record["started"] == own["started"] || record["path"] == own["path"])
    }
}

/// Lets the program `pid` of this user send events.
pub fn record(place: &Place, pid: u32) -> io::Result<()> {
    let program = of_system::program(pid).filter(|program| program.is_of_this_user).ok_or_else(|| io::Error::other("the system does not say that this user runs it"))?;
    let file = format!("{}/{pid}.json", place.callers());
    if read_object(&file).as_ref() == Some(&program.record()) {
        return Ok(());
    }
    place.create()?;
    fs::create_dir_all(place.callers())?;
    for old in fs::read_dir(place.callers())?.flatten() {
        let made = old.metadata().and_then(|meta| meta.modified()).ok();
        if made.and_then(|made| SystemTime::now().duration_since(made).ok()).is_some_and(|age| age > KEPT_FOR) {
            let _ = fs::remove_file(old.path());
        }
    }
    replace(&file, &program.record())
}

/// Records the Claude Code that started this program.
pub fn record_parent(place: &Place) -> Result<(), String> {
    let parent = of_system::parent().ok_or("the system does not say which program started this one, and the door takes events of Claude Code alone")?;
    if !parent.name().starts_with(CLAUDE_CODE) {
        return Err(format!("this session is run by {}, and the door takes events of Claude Code's own program alone", parent.path));
    }
    record(place, parent.pid).map_err(|error| error.to_string())
}

fn judged(program: Option<Program>, records: &[Value]) -> Result<(), String> {
    let Some(program) = program else { return Err("refused: the system does not say which program asks".into()) };
    if !program.is_of_this_user {
        return Err(format!("refused: {} runs as another user", program.path));
    }
    if program.is_recorded(records) {
        return Ok(());
    }
    Err(format!("refused: {} is not the Claude Code that started these checks. A session that began before them is known from its next prompt on", program.path))
}

/// Whether the program that connected from the port `from` to the port `to` may send events.
pub fn may_send(place: &Place, from: u16, to: u16) -> Result<(), String> {
    let entries = fs::read_dir(place.callers()).into_iter().flatten().flatten();
    let records: Vec<Value> = entries.filter_map(|entry| read_object(&entry.path().to_string_lossy())).collect();
    judged(of_system::caller(from, to), &records)
}

#[cfg(windows)]
mod of_system {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_CLASS, TCP_TABLE_OWNER_PID_CONNECTIONS, TCP_TABLE_OWNER_PID_LISTENER};
    use windows_sys::Win32::Networking::WinSock::AF_INET;
    use windows_sys::Win32::Security::{EqualSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};

    use super::Program;

    const LOOPBACK: u32 = u32::from_ne_bytes([127, 0, 0, 1]);
    /// The table grows between asking for its size and reading it.
    const TRIES: usize = 5;
    const LONGEST_PATH: usize = 32_768;

    struct Handle(HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle was checked when it was opened and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    fn port_of(field: u32) -> u16 {
        u16::from_be(field as u16)
    }

    fn rows(class: TCP_TABLE_CLASS) -> Vec<MIB_TCPROW_OWNER_PID> {
        let mut size = 0;
        for _ in 0..TRIES {
            let mut held = vec![0u32; (size as usize).div_ceil(size_of::<u32>()).max(1)];
            size = (held.len() * size_of::<u32>()) as u32;
            // SAFETY: the call writes at most the size it is given, and gives the size it needs when that is too small.
            if unsafe { GetExtendedTcpTable(held.as_mut_ptr().cast(), &mut size, 0, u32::from(AF_INET), class, 0) } != NO_ERROR {
                continue;
            }
            let count = held[0] as usize;
            // SAFETY: on success the buffer holds the count and then as many rows, each of them plain numbers of four bytes.
            return unsafe { std::slice::from_raw_parts(held.as_ptr().add(1).cast::<MIB_TCPROW_OWNER_PID>(), count) }.to_vec();
        }
        Vec::new()
    }

    /// The token's user, in the structure the system writes, whose pointer leads into the same buffer.
    fn user_of(process: HANDLE) -> Option<Vec<u64>> {
        let mut token = null_mut();
        // SAFETY: the process is open and the handle is checked before use.
        if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
            return None;
        }
        let token = Handle(token);
        let mut size = 0;
        // SAFETY: with no buffer it only gives the size.
        unsafe { GetTokenInformation(token.0, TokenUser, null_mut(), 0, &mut size) };
        let mut held = vec![0u64; (size as usize).div_ceil(size_of::<u64>()).max(size_of::<TOKEN_USER>())];
        // SAFETY: the buffer is at least as large as the size it is given.
        let read = unsafe { GetTokenInformation(token.0, TokenUser, held.as_mut_ptr().cast::<c_void>(), size, &mut size) };
        (read != 0).then_some(held)
    }

    fn is_own_user(process: HANDLE) -> bool {
        // SAFETY: the pseudo handle of this process needs no close.
        let Some((theirs, own)) = user_of(process).zip(user_of(unsafe { GetCurrentProcess() })) else { return false };
        // SAFETY: both buffers hold a user whose identifier lies in the same buffer, and both outlive the call.
        unsafe { EqualSid((*theirs.as_ptr().cast::<TOKEN_USER>()).User.Sid, (*own.as_ptr().cast::<TOKEN_USER>()).User.Sid) != 0 }
    }

    fn started(process: HANDLE) -> Option<u64> {
        let mut times = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut times;
        // SAFETY: the process is open and the structures outlive the call.
        let read = unsafe { GetProcessTimes(process, created, exited, kernel, user) };
        (read != 0).then_some(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
    }

    pub fn program(pid: u32) -> Option<Program> {
        // SAFETY: the handle is checked before use.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            return None;
        }
        let process = Handle(process);
        let mut path = vec![0u16; LONGEST_PATH];
        let mut length = path.len() as u32;
        // SAFETY: the call writes at most the length it is given, and then gives the length it wrote.
        if unsafe { QueryFullProcessImageNameW(process.0, 0, path.as_mut_ptr(), &mut length) } == 0 {
            return None;
        }
        Some(Program { pid, started: started(process.0)?, path: String::from_utf16_lossy(&path[..length as usize]), is_of_this_user: is_own_user(process.0) })
    }

    fn parent_pid(pid: u32) -> Option<u32> {
        // SAFETY: the entry states its own size, and the snapshot outlives its use.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return None;
            }
            let snapshot = Handle(snapshot);
            let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..PROCESSENTRY32W::default() };
            let mut found = Process32FirstW(snapshot.0, &mut entry);
            while found != 0 && entry.th32ProcessID != pid {
                found = Process32NextW(snapshot.0, &mut entry);
            }
            (found != 0).then_some(entry.th32ParentProcessID)
        }
    }

    /// The program that started this one; `None` when it has ended, as its number may be another's by now.
    pub fn parent() -> Option<Program> {
        let own = program(std::process::id())?;
        program(parent_pid(own.pid)?).filter(|parent| parent.started <= own.started)
    }

    pub fn caller(from: u16, to: u16) -> Option<Program> {
        let is_theirs = |row: &&MIB_TCPROW_OWNER_PID| row.dwLocalAddr == LOOPBACK && port_of(row.dwLocalPort) == from && row.dwRemoteAddr == LOOPBACK && port_of(row.dwRemotePort) == to;
        program(rows(TCP_TABLE_OWNER_PID_CONNECTIONS).iter().find(is_theirs)?.dwOwningPid)
    }

    /// The program that has `port` of 127.0.0.1, `None` when none has. One that listens on every address does not keep the
    /// door from it.
    pub fn holder(port: u16) -> Option<Program> {
        let pid = rows(TCP_TABLE_OWNER_PID_LISTENER).into_iter().find(|row| row.dwLocalAddr == LOOPBACK && port_of(row.dwLocalPort) == port)?.dwOwningPid;
        Some(program(pid).unwrap_or_else(|| Program { pid, started: 0, path: format!("process {pid}"), is_of_this_user: false }))
    }
}

/// No event is taken here until the caller can be told: every call is refused.
#[cfg(unix)]
mod of_system {
    use super::Program;

    pub fn program(_pid: u32) -> Option<Program> {
        None
    }

    pub fn parent() -> Option<Program> {
        None
    }

    pub fn caller(_from: u16, _to: u16) -> Option<Program> {
        None
    }

    pub fn holder(_port: u16) -> Option<Program> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(pid: u32, started: u64, path: &str, is_of_this_user: bool) -> Program {
        Program { pid, started, path: path.into(), is_of_this_user }
    }

    #[test]
    fn only_the_recorded_program_of_this_user_may_send() {
        let recorded = [program(7, 100, "/home/ann/bin/claude", true).record()];
        let asked = |program: Option<Program>| judged(program, &recorded);
        assert_eq!(asked(Some(program(7, 100, "/home/ann/bin/claude", true))), Ok(()));
        assert_eq!(asked(Some(program(7, 100, "/home/ann/bin/claude.old", true))), Ok(()), "an update renamed the running program");
        assert_eq!(asked(Some(program(9, 300, "/home/ann/bin/claude", true))), Ok(()), "another session of the same program");
        for (program, why) in [
            (Some(program(7, 100, "/home/ann/bin/claude", false)), "another user"),
            (Some(program(8, 100, "/tmp/claude", true)), "is not the Claude Code"),
            (Some(program(7, 200, "/usr/bin/curl", true)), "is not the Claude Code"),
            (None, "does not say"),
        ] {
            assert!(asked(program).unwrap_err().contains(why), "{why}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_system_names_the_program_at_each_end() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let own = std::env::current_exe().unwrap();
        for found in [holder(port), of_system::caller(stream.local_addr().unwrap().port(), port)] {
            let found = found.unwrap();
            assert!(found.is_of_this_user && found.pid == std::process::id() && Path::new(&found.path) == own, "{found:?}");
        }
        assert!(of_system::parent().is_some_and(|parent| parent.pid != std::process::id()));
    }
}
