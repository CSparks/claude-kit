//! Linux: `/proc/net/tcp` has the number of each socket, and `/proc/<pid>/fd` the sockets a program has open.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use super::linux_text::{caller_socket, listener_socket, path_of, stat_of, Stat};
use super::{opener, unseen, Program};

const TABLES: [&str; 2] = ["/proc/net/tcp", "/proc/net/tcp6"];

fn stat(pid: u32) -> Option<Stat> {
    stat_of(&String::from_utf8_lossy(&fs::read(format!("/proc/{pid}/stat")).ok()?))
}

/// None for one of another user, whose file the system keeps to itself.
pub fn program(pid: u32) -> Option<Program> {
    let link = fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    let user = |process: &str| fs::metadata(format!("/proc/{process}")).ok().map(|folder| folder.uid());
    let is_of_this_user = user(&pid.to_string())? == user("self")?;
    Some(Program { pid, started: stat(pid)?.started, path: path_of(&link.to_string_lossy()).to_string(), is_of_this_user })
}

/// The program that started this one; `None` when it has ended, as its number may be another's by now.
pub fn parent() -> Option<Program> {
    let own = stat(std::process::id())?;
    program(own.parent).filter(|parent| parent.started <= own.started)
}

fn has_open(pid: u32, socket: &Path) -> bool {
    let files = fs::read_dir(format!("/proc/{pid}/fd")).into_iter().flatten().flatten();
    files.map(|file| fs::read_link(file.path())).any(|link| link.is_ok_and(|link| link == socket))
}

fn owner(socket: u64) -> Option<Program> {
    let link = format!("socket:[{socket}]");
    let processes = fs::read_dir("/proc").ok()?.flatten().filter_map(|entry| entry.file_name().to_str()?.parse().ok());
    opener(processes.filter(|pid| has_open(*pid, Path::new(&link))).filter_map(program))
}

fn socket(find: impl Fn(&str) -> Option<u64>) -> Option<u64> {
    TABLES.iter().find_map(|table| find(&fs::read_to_string(table).ok()?))
}

pub fn caller(from: u16, to: u16) -> Option<Program> {
    owner(socket(|table| caller_socket(table, from, to))?)
}

/// The program that has `port` of 127.0.0.1, `None` when none has. One that listens on every address is not told.
pub fn holder(port: u16) -> Option<Program> {
    let socket = socket(|table| listener_socket(table, port))?;
    Some(owner(socket).unwrap_or_else(unseen))
}
