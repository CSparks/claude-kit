//! Which program is at the end of a connection of this machine, asked of the system: Windows by its table of connections, Linux
//! by `/proc`, macOS by `libproc`. What the system does not say is `None`. This folder uses the standard library and the system
//! alone, so `rustc --test` builds it for another system without the rest of the workspace.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(target_os = "linux", test))]
mod linux_text;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(target_os = "macos", test))]
mod macos_layout;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{caller, holder, parent, program};
#[cfg(target_os = "macos")]
pub use macos::{caller, holder, parent, program};
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub use unknown::{caller, holder, parent, program};
#[cfg(windows)]
pub use windows::{caller, holder, parent, program};

/// A running program, as the system has it.
#[derive(Clone, Debug)]
pub struct Program {
    pub pid: u32,
    /// When it started, in the system's own count: a process number is given out again.
    pub started: u64,
    pub path: String,
    pub is_of_this_user: bool,
}

/// Of the programs that have a socket open the one that opened it: the others got it from their parent.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn opener(programs: impl Iterator<Item = Program>) -> Option<Program> {
    programs.min_by_key(|program| program.started)
}

/// A program that has the port, though the system does not let this user see which.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn unseen() -> Program {
    Program { pid: 0, started: 0, path: "a program of another user".into(), is_of_this_user: false }
}

/// No event is taken on this system: every call is refused.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod unknown {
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

#[cfg(all(test, any(windows, target_os = "linux", target_os = "macos")))]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};
    use std::path::Path;

    #[test]
    fn the_system_names_the_program_at_each_end() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let own = std::env::current_exe().unwrap();
        for found in [holder(port), caller(stream.local_addr().unwrap().port(), port)] {
            let found = found.unwrap();
            assert!(found.is_of_this_user && found.pid == std::process::id() && Path::new(&found.path) == own, "{found:?}");
        }
        assert!(caller(port, stream.local_addr().unwrap().port()).is_none_or(|end| end.pid == std::process::id()));
        drop((listener, stream));
        assert!(holder(port).is_none(), "nothing listens there any more");
    }

    #[test]
    fn the_system_names_the_program_that_started_this_one() {
        let (own, parent) = (program(std::process::id()).unwrap(), parent().unwrap());
        assert!(parent.pid != own.pid && parent.started <= own.started && Path::new(&parent.path).is_file(), "{parent:?}");
    }

    #[test]
    fn a_connection_or_a_process_that_is_not_there_is_none() {
        assert!(caller(1, 2).is_none() && holder(1).is_none() && program(u32::MAX - 1).is_none());
    }
}
