//! The Windows calls behind the process table.

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

use super::Row;

const TICKS_PER_MS: u64 = 10_000;

/// A handle this value owns.
pub(crate) struct Owned(pub(crate) HANDLE);

impl Owned {
    pub(crate) fn new(handle: HANDLE) -> Option<Owned> {
        (!handle.is_null() && handle != INVALID_HANDLE_VALUE).then_some(Owned(handle))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the handle is this value's and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// When a process was made, since 1601, and the CPU time it has used, both in steps of 100 ns.
pub(crate) struct Times {
    pub(crate) made: u64,
    pub(crate) cpu: u64,
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

pub(crate) fn times_of(process: HANDLE) -> Option<Times> {
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut made, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: four places to write to, and a handle that is open for the length of the call.
    let read = unsafe { GetProcessTimes(process, &mut made, &mut exited, &mut kernel, &mut user) } != 0;
    read.then(|| Times { made: ticks(made), cpu: ticks(kernel) + ticks(user) })
}

pub(super) fn cpu_ms(pid: u32) -> Option<u64> {
    // SAFETY: plain numbers; the handle is checked.
    let process = Owned::new(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) })?;
    times_of(process.0).map(|times| times.cpu / TICKS_PER_MS)
}

pub(crate) fn rows() -> Option<Vec<Row>> {
    let mut found = Vec::new();
    // SAFETY: a snapshot of all processes.
    let snapshot = Owned::new(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) })?;
    // SAFETY: plain numbers; `dwSize` is set as the call requires.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = u32::try_from(size_of::<PROCESSENTRY32W>()).ok()?;
    // SAFETY: the snapshot is open and `entry` is a sized entry for the walk to fill.
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while more != 0 {
        let end = entry.szExeFile.iter().position(|unit| *unit == 0).unwrap_or(entry.szExeFile.len());
        found.push(Row { pid: entry.th32ProcessID, parent: entry.th32ParentProcessID, name: String::from_utf16_lossy(&entry.szExeFile[..end]) });
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    Some(found)
}
