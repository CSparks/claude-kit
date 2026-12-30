//! Hands an open port from one process to the next, so that no connection finds it closed in between. The port is open until the
//! last process that has it ends.

pub use of_system::{give, is_asked, take};

#[cfg(windows)]
mod of_system {
    use std::io;
    use std::mem::size_of;
    use std::net::TcpListener;
    use std::os::windows::io::{AsRawSocket, FromRawSocket};

    use windows_sys::Win32::Networking::WinSock::{
        WSADuplicateSocketW, WSAGetLastError, WSAPoll, WSASocketW, FROM_PROTOCOL_INFO, INVALID_SOCKET, POLLRDNORM, SOCKET, WSAPOLLFD, WSAPROTOCOL_INFOW, WSA_FLAG_NO_HANDLE_INHERIT, WSA_FLAG_OVERLAPPED,
    };

    const HEX: u32 = 16;

    fn last_error() -> io::Error {
        // SAFETY: it reads the error of this thread.
        io::Error::from_raw_os_error(unsafe { WSAGetLastError() })
    }

    /// What `process` alone needs to open the port of `listener` too.
    pub fn give(listener: &TcpListener, process: u32) -> io::Result<String> {
        let mut info = WSAPROTOCOL_INFOW::default();
        // SAFETY: the socket is open and the structure outlives the call.
        if unsafe { WSADuplicateSocketW(listener.as_raw_socket() as SOCKET, process, &mut info) } != 0 {
            return Err(last_error());
        }
        // SAFETY: a plain structure of numbers without gaps, read as its own bytes.
        let bytes = unsafe { std::slice::from_raw_parts((&raw const info).cast::<u8>(), size_of::<WSAPROTOCOL_INFOW>()) };
        Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    pub fn take(given: &str) -> io::Result<TcpListener> {
        let bytes: Option<Vec<u8>> = given.as_bytes().chunks(2).map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, HEX).ok()).collect();
        let bytes = bytes.filter(|bytes| bytes.len() == size_of::<WSAPROTOCOL_INFOW>()).ok_or_else(|| io::Error::other("the port was given in another form"))?;
        // SAFETY: as many bytes as the structure has, of which each value is one of its numbers.
        let info: WSAPROTOCOL_INFOW = unsafe { std::ptr::read_unaligned(bytes.as_ptr().cast()) };
        // SAFETY: the structure outlives the call; the system checks what it names.
        let socket = unsafe { WSASocketW(FROM_PROTOCOL_INFO, FROM_PROTOCOL_INFO, FROM_PROTOCOL_INFO, &info, 0, WSA_FLAG_OVERLAPPED | WSA_FLAG_NO_HANDLE_INHERIT) };
        if socket == INVALID_SOCKET {
            return Err(last_error());
        }
        // SAFETY: a listening socket nobody else in this process owns.
        Ok(unsafe { TcpListener::from_raw_socket(socket as _) })
    }

    /// Whether a connection waits to be accepted.
    pub fn is_asked(listener: &TcpListener) -> bool {
        let mut asked = WSAPOLLFD { fd: listener.as_raw_socket() as SOCKET, events: POLLRDNORM, revents: 0 };
        // SAFETY: one structure, which outlives the call; with no wait it returns at once.
        unsafe { WSAPoll(&mut asked, 1, 0) > 0 && asked.revents & POLLRDNORM != 0 }
    }
}

/// Every call of the next door that finds the port closed is refused, so it opens it at once when the first one lets it go.
#[cfg(unix)]
mod of_system {
    use std::io;
    use std::net::TcpListener;

    pub fn give(_listener: &TcpListener, _process: u32) -> io::Result<String> {
        Err(io::Error::other("this system hands no port over yet: the door of the older copy goes on until no session needs it"))
    }

    pub fn take(_given: &str) -> io::Result<TcpListener> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn is_asked(_listener: &TcpListener) -> bool {
        false
    }
}
