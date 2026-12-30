//! macOS: `libproc`, a part of the system library, lists the open files of each program with both ends of a socket. It has
//! never run on a Mac: only its types were checked, and [`super::macos_layout`] was tested on made-up structures.

use std::ffi::{c_int, c_void};
use std::ptr::null_mut;

use super::macos_layout::{files, process, socket};
use super::{opener, unseen, Program};

extern "C" {
    fn proc_listpids(kind: u32, of: u32, buffer: *mut c_void, size: c_int) -> c_int;
    fn proc_pidinfo(pid: c_int, kind: c_int, argument: u64, buffer: *mut c_void, size: c_int) -> c_int;
    fn proc_pidfdinfo(pid: c_int, file: c_int, kind: c_int, buffer: *mut c_void, size: c_int) -> c_int;
    fn proc_pidpath(pid: c_int, buffer: *mut c_void, size: u32) -> c_int;
    fn geteuid() -> u32;
}

const EVERY_PROCESS: u32 = 1;
const OPEN_FILES: c_int = 1;
const PROCESS: c_int = 3;
const SOCKET: c_int = 3;
const LONGEST_PATH: usize = 4096;
/// Room for what is opened or started between asking for the size and reading.
const SPARE: usize = 64;

/// What `ask` writes in a buffer of `size` bytes, as long as it says it is.
fn filled(size: usize, ask: impl Fn(*mut c_void, c_int) -> c_int) -> Option<Vec<u8>> {
    let mut held = vec![0u8; size];
    let written = usize::try_from(ask(held.as_mut_ptr().cast(), c_int::try_from(size).ok()?)).ok().filter(|written| (1..=size).contains(written))?;
    held.truncate(written);
    Some(held)
}

/// The same of a list of entries of `each` bytes: with no buffer the system gives the size it needs.
fn listed(each: usize, ask: impl Fn(*mut c_void, c_int) -> c_int) -> Option<Vec<u8>> {
    let needed = usize::try_from(ask(null_mut(), 0)).ok().filter(|needed| *needed > 0)?;
    filled(needed + SPARE * each, ask)
}

fn process_of(pid: c_int) -> Option<process::Process> {
    // SAFETY: the call writes at most the size it is given.
    process::read(&filled(process::SIZE, |buffer, size| unsafe { proc_pidinfo(pid, PROCESS, 0, buffer, size) })?)
}

pub fn program(pid: u32) -> Option<Program> {
    let number = c_int::try_from(pid).ok()?;
    let process = process_of(number)?;
    // SAFETY: the call writes at most the size it is given, and gives the length it wrote.
    let path = filled(LONGEST_PATH, |buffer, size| unsafe { proc_pidpath(number, buffer, size as u32) })?;
    // SAFETY: it only reads the user of this process.
    let own = unsafe { geteuid() };
    Some(Program { pid, started: process.started, path: String::from_utf8_lossy(&path).into_owned(), is_of_this_user: process.user == own })
}

/// The program that started this one; `None` when it has ended, as its number may be another's by now.
pub fn parent() -> Option<Program> {
    let own = process_of(c_int::try_from(std::process::id()).ok()?)?;
    program(own.parent).filter(|parent| parent.started <= own.started)
}

fn sockets(pid: c_int) -> Vec<socket::Socket> {
    // SAFETY: with no buffer it gives the size alone, and else writes at most the size it is given.
    let Some(open) = listed(files::SIZE, |buffer, size| unsafe { proc_pidinfo(pid, OPEN_FILES, 0, buffer, size) }) else { return Vec::new() };
    let read = |file: i32| {
        // SAFETY: the call writes at most the size it is given.
        socket::read(&filled(socket::SIZE, |buffer, size| unsafe { proc_pidfdinfo(pid, file, SOCKET, buffer, size) })?)
    };
    files::sockets(&open).into_iter().filter_map(read).collect()
}

fn owner(is_it: impl Fn(&socket::Socket) -> bool) -> Option<Program> {
    // SAFETY: as above.
    let listed = listed(size_of::<c_int>(), |buffer, size| unsafe { proc_listpids(EVERY_PROCESS, 0, buffer, size) })?;
    let processes = listed.chunks_exact(size_of::<c_int>()).filter_map(|pid| Some(c_int::from_ne_bytes(pid.try_into().ok()?)));
    opener(processes.filter(|pid| sockets(*pid).iter().any(&is_it)).filter_map(|pid| program(u32::try_from(pid).ok()?)))
}

pub fn caller(from: u16, to: u16) -> Option<Program> {
    owner(|socket| !socket.listens && socket.local == from && socket.remote == Some(to))
}

/// The program that has `port` of 127.0.0.1, `None` when none has. One that listens on every address is not told. The files of
/// another user's program are not shown, so whether one has the port is seen by taking it.
pub fn holder(port: u16) -> Option<Program> {
    let own = owner(|socket| socket.listens && socket.local == port);
    let is_taken = || std::net::TcpListener::bind(("127.0.0.1", port)).is_err_and(|error| error.kind() == std::io::ErrorKind::AddrInUse);
    own.or_else(|| is_taken().then(unseen))
}
