//! The command lines of the running processes. On Windows they are read from the system itself, and no program is started.

#[cfg(windows)]
use crate::process_table::rows;

/// The command line of process `pid`, `None` when it is gone or closed to this user.
#[cfg(windows)]
pub fn of(pid: u32) -> Option<String> {
    use std::mem::size_of;

    use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
    use windows_sys::Win32::Foundation::UNICODE_STRING;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    use crate::process_table::windows::Owned;

    /// The longest command line and the header before it.
    const LINE_BYTES: usize = u16::MAX as usize + 1 + size_of::<UNICODE_STRING>();
    // Eight bytes at a time: the header at the start of the buffer holds a pointer.
    let mut held = vec![0u64; LINE_BYTES.div_ceil(size_of::<u64>())];
    let size = u32::try_from(held.len() * size_of::<u64>()).ok()?;
    // SAFETY: plain numbers; the handle is checked.
    let process = Owned::new(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) })?;
    // SAFETY: the call writes at most the size it is given.
    let status = unsafe { NtQueryInformationProcess(process.0, ProcessCommandLineInformation, held.as_mut_ptr().cast(), size, std::ptr::null_mut()) };
    if status < 0 {
        return None;
    }
    // SAFETY: on success the buffer starts with a header whose text lies in the same buffer.
    unsafe {
        let text = &*held.as_ptr().cast::<UNICODE_STRING>();
        (!text.Buffer.is_null()).then(|| String::from_utf16_lossy(std::slice::from_raw_parts(text.Buffer, usize::from(text.Length) / size_of::<u16>())))
    }
}

#[cfg(not(windows))]
pub fn of(pid: u32) -> Option<String> {
    let listed = crate::start::hidden("ps").args(["-o", "args=", "-p", &pid.to_string()]).output().ok()?;
    let line = String::from_utf8_lossy(&listed.stdout).trim().to_string();
    (listed.status.success() && !line.is_empty()).then_some(line)
}

/// The command line of every process this user may read, `None` when the processes cannot be listed.
#[cfg(windows)]
pub fn every() -> Option<Vec<String>> {
    Some(rows()?.into_iter().filter_map(|row| of(row.pid)).collect())
}

#[cfg(not(windows))]
pub fn every() -> Option<Vec<String>> {
    let listed = crate::start::hidden("ps").args(["-eo", "args="]).output().ok()?;
    listed.status.success().then(|| String::from_utf8_lossy(&listed.stdout).lines().map(str::to_string).collect())
}

/// The program file of process `pid` by its real path, whatever link it was started through.
#[cfg(windows)]
fn program_file(pid: u32) -> Option<String> {
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};

    use crate::process_table::windows::Owned;

    const LONGEST_PATH: usize = 32_768;
    let mut path = vec![0u16; LONGEST_PATH];
    let mut length = u32::try_from(path.len()).ok()?;
    // SAFETY: plain numbers; the handle is checked.
    let process = Owned::new(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) })?;
    // SAFETY: the call writes at most `length` units into `path` and sets `length` to what it wrote.
    let read = unsafe { QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length) } != 0;
    read.then(|| String::from_utf16_lossy(&path[..length as usize]))
}

/// One running process. What is closed to this user is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Running {
    pub pid: u32,
    /// The image name, `cargo.exe`.
    pub name: String,
    pub file: String,
    pub line: String,
}

/// Every process with its program file and command line, `None` when the processes cannot be listed.
#[cfg(windows)]
pub fn running() -> Option<Vec<Running>> {
    let of_row = |row: crate::process_table::Row| Running { pid: row.pid, name: row.name, file: program_file(row.pid).unwrap_or_default(), line: of(row.pid).unwrap_or_default() };
    Some(rows()?.into_iter().map(of_row).collect()).filter(|all: &Vec<Running>| !all.is_empty())
}

/// A program's name may hold spaces, so names and arguments are two listings matched by their number.
#[cfg(not(windows))]
pub fn running() -> Option<Vec<Running>> {
    let listed = |column: &str| {
        let out = crate::start::hidden("ps").args(["-axo", &format!("pid=,{column}=")]).output().ok().filter(|out| out.status.success())?;
        let row = |line: &str| {
            let (pid, text) = line.trim_start().split_once(char::is_whitespace)?;
            Some((pid.parse::<u32>().ok()?, text.trim_start().to_string()))
        };
        Some(String::from_utf8_lossy(&out.stdout).lines().filter_map(row).collect::<Vec<_>>())
    };
    let lines: std::collections::HashMap<u32, String> = listed("args")?.into_iter().collect();
    let of_row = |(pid, file): (u32, String)| {
        let file = file.trim().to_string();
        Running { pid, name: file.rsplit('/').next().unwrap_or("").to_string(), line: lines.get(&pid).cloned().unwrap_or_default(), file }
    };
    Some(listed("comm")?.into_iter().map(of_row).collect()).filter(|all: &Vec<Running>| !all.is_empty())
}

/// The program file of every process this user may read, `None` when the processes cannot be listed.
#[cfg(windows)]
pub fn program_files() -> Option<Vec<String>> {
    Some(rows()?.into_iter().filter_map(|row| program_file(row.pid)).collect())
}

/// The program file of every process this user may read. A system without `/proc` tells none.
#[cfg(not(windows))]
pub fn program_files() -> Option<Vec<String>> {
    let read = |entry: std::fs::DirEntry| Some(std::fs::read_link(entry.path().join("exe")).ok()?.to_string_lossy().into_owned());
    Some(std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(read).collect())
}

/// One entry per running program file `name`, `None` for a line that cannot be read; `None` when the processes cannot be
/// listed.
#[cfg(windows)]
pub fn of_program(name: &str) -> Option<Vec<Option<String>>> {
    Some(rows()?.into_iter().filter(|row| row.name.eq_ignore_ascii_case(name)).map(|row| of(row.pid)).collect())
}

/// Whether process `pid` runs and its command line has the word `argument`: its number may be another program's by now.
#[cfg(windows)]
pub fn runs_with(pid: u32, argument: &str) -> bool {
    of(pid).is_some_and(|line| line.split_whitespace().any(|word| word == argument))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_program_is_among_the_command_lines() {
        let own = std::env::current_exe().unwrap().file_stem().unwrap().to_string_lossy().to_lowercase();
        assert!(every().unwrap().iter().any(|line| line.to_lowercase().contains(&own)));
        let files = program_files().unwrap();
        assert!(files.is_empty() || files.iter().any(|file| file.to_lowercase().contains(&own)));
        assert!(!cfg!(windows) || !files.is_empty());
        let me = running().unwrap().into_iter().find(|one| one.pid == std::process::id()).unwrap();
        assert!([&me.name, &me.file, &me.line].iter().all(|text| text.to_lowercase().contains(&own)), "{me:?}");
    }

    #[cfg(windows)]
    #[test]
    fn a_program_is_found_by_its_file_name_and_its_words() {
        let own = std::env::current_exe().unwrap();
        let name = own.file_name().unwrap().to_string_lossy().to_uppercase();
        let lines = of_program(&name).unwrap();
        assert!(lines.iter().flatten().any(|line| line.to_uppercase().contains(name.trim_end_matches(".EXE"))), "{lines:?}");
        assert_eq!(of_program("no such program.exe"), Some(Vec::new()));
        assert!(!runs_with(std::process::id(), "a word no test is started with"));
        assert_eq!(of(u32::MAX - 3), None);
    }
}
