//! Which program is at the other end of a connection of this machine, read from the system itself: nothing the program says of
//! itself counts. An event is taken from Claude Code alone, run by the user of the door.

use std::path::Path;

pub use of_system::holder;

/// The name of Claude Code's own program.
const CLAUDE_CODE: &str = "claude";
/// The name of the program that has the door.
const DOOR: &str = "hook-service";

/// A running program, as the system has it.
pub struct Program {
    pub path: String,
    pub is_of_this_user: bool,
}

impl Program {
    fn is_named(&self, name: &str) -> bool {
        Path::new(&self.path).file_stem().is_some_and(|stem| stem.eq_ignore_ascii_case(name))
    }

    pub fn is_a_door(&self) -> bool {
        self.is_of_this_user && self.is_named(DOOR)
    }
}

fn judged(program: Option<Program>, also: Option<&str>) -> Result<(), String> {
    let Some(program) = program else { return Err("refused: the system does not say which program asks".into()) };
    if !program.is_of_this_user {
        return Err(format!("refused: {} runs as another user", program.path));
    }
    let is_known = program.is_named(CLAUDE_CODE) || also.is_some_and(|also| Path::new(also) == Path::new(&program.path));
    if is_known { Ok(()) } else { Err(format!("refused: {} is not Claude Code", program.path)) }
}

/// Whether the program that connected from the port `from` to the port `to` may send events; `also` is one more that may.
pub fn may_send(from: u16, to: u16, also: Option<&str>) -> Result<(), String> {
    judged(of_system::caller(from, to), also)
}

#[cfg(windows)]
mod of_system {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_CLASS, TCP_TABLE_OWNER_PID_CONNECTIONS, TCP_TABLE_OWNER_PID_LISTENER};
    use windows_sys::Win32::Networking::WinSock::AF_INET;
    use windows_sys::Win32::Security::{EqualSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};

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

    fn program(pid: u32) -> Option<Program> {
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
        Some(Program { path: String::from_utf16_lossy(&path[..length as usize]), is_of_this_user: is_own_user(process.0) })
    }

    pub fn caller(from: u16, to: u16) -> Option<Program> {
        let is_theirs = |row: &&MIB_TCPROW_OWNER_PID| row.dwLocalAddr == LOOPBACK && port_of(row.dwLocalPort) == from && row.dwRemoteAddr == LOOPBACK && port_of(row.dwRemotePort) == to;
        program(rows(TCP_TABLE_OWNER_PID_CONNECTIONS).iter().find(is_theirs)?.dwOwningPid)
    }

    /// The program that has `port` of 127.0.0.1, `None` when none has. One that listens on every address does not keep the
    /// door from it.
    pub fn holder(port: u16) -> Option<Program> {
        let row = rows(TCP_TABLE_OWNER_PID_LISTENER).into_iter().find(|row| row.dwLocalAddr == LOOPBACK && port_of(row.dwLocalPort) == port)?;
        Some(program(row.dwOwningPid).unwrap_or_else(|| Program { path: format!("process {}", row.dwOwningPid), is_of_this_user: false }))
    }
}

/// No event is taken here until the caller can be told: every call is refused.
#[cfg(unix)]
mod of_system {
    use super::Program;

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

    fn program(path: &str, is_of_this_user: bool) -> Option<Program> {
        Some(Program { path: path.into(), is_of_this_user })
    }

    #[test]
    fn only_claude_code_of_this_user_may_send() {
        assert_eq!(judged(program("/home/ann/bin/claude", true), None), Ok(()));
        assert_eq!(judged(program("/tests/door", true), Some("/tests/door")), Ok(()));
        for (program, why) in [
            (program("/home/bob/bin/claude", false), "another user"),
            (program("/usr/bin/curl", true), "not Claude Code"),
            (program("/usr/bin/not-claude", true), "not Claude Code"),
            (None, "does not say"),
        ] {
            assert!(judged(program, Some("/tests/door")).unwrap_err().contains(why), "{why}");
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
            assert!(found.is_of_this_user && Path::new(&found.path) == own, "{}", found.path);
        }
    }
}
