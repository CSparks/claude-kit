//! A Windows job object holding one program and what it starts, so the limit can end all of it, a process whose parent has
//! already exited included.
//!
//! The program runs from its start on and enters the job right after it. Started suspended it would wait for ever when
//! this process ended before letting it run. What it started before it was in the job is found by its parent instead.

use std::os::windows::io::AsRawHandle;
use std::process::Child;
use std::time::SystemTime;

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};

/// 1970-01-01 in the 100 ns steps since 1601 that Windows counts in.
const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
const NS_PER_TICK: u128 = 100;

/// A handle this value owns.
struct Owned(HANDLE);

impl Owned {
    fn new(handle: HANDLE) -> Option<Owned> {
        (!handle.is_null() && handle != INVALID_HANDLE_VALUE).then_some(Owned(handle))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the handle is this value's and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// Closing its handle ends nothing: only [`Job::end_with`] does.
pub(super) struct Job {
    handle: Owned,
    /// From then on whatever the program starts is in the job.
    holds_from: u64,
}

impl Job {
    /// Puts `child` in a job of its own, which a process leaves only when that process asks to when it starts another.
    /// `None` when the system gives no job.
    pub(super) fn adopt(child: &Child) -> Option<Job> {
        // SAFETY: null attributes and name ask for an unnamed job.
        let handle = Owned::new(unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) })?;
        // SAFETY: the structure is plain numbers, for which zero means unset.
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_BREAKAWAY_OK;
        let size = u32::try_from(std::mem::size_of_val(&limits)).ok()?;
        // SAFETY: the pointer and size describe `limits`, which outlives the call; both handles are open.
        let held = unsafe {
            SetInformationJobObject(handle.0, JobObjectExtendedLimitInformation, std::ptr::from_ref(&limits).cast(), size) != 0
                && AssignProcessToJobObject(handle.0, child.as_raw_handle()) != 0
        };
        held.then(|| Job { handle, holds_from: now_ticks() })
    }

    /// Ends every process in the job, and what `child` started before it was in.
    pub(super) fn end_with(&self, child: &Child) {
        let early = started_by(child, self.holds_from);
        // SAFETY: the handle is this job's.
        unsafe { TerminateJobObject(self.handle.0, 1) };
        for process in early {
            // SAFETY: the handle is open.
            unsafe { TerminateProcess(process.0, 1) };
        }
    }
}

fn now_ticks() -> u64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    UNIX_EPOCH_TICKS + u64::try_from(since.as_nanos() / NS_PER_TICK).unwrap_or(0)
}

fn created(process: HANDLE) -> Option<u64> {
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut made, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: four places to write to, and a handle that is open for the length of the call.
    let read = unsafe { GetProcessTimes(process, &mut made, &mut exited, &mut kernel, &mut user) } != 0;
    read.then(|| (u64::from(made.dwHighDateTime) << 32) | u64::from(made.dwLowDateTime))
}

/// Each process's id and its parent's.
fn parents() -> Vec<(u32, u32)> {
    let mut found = Vec::new();
    // SAFETY: a snapshot of all processes.
    let Some(snapshot) = Owned::new(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else { return found };
    // SAFETY: plain numbers; `dwSize` is set as the call requires.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).unwrap_or_default();
    // SAFETY: the snapshot is open and `entry` is a sized entry for the walk to fill.
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while more != 0 {
        found.push((entry.th32ProcessID, entry.th32ParentProcessID));
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    found
}

/// What `child` started before `until`, and all that came of it. A process older than its parent only has the id of an
/// earlier one.
fn started_by(child: &Child, until: u64) -> Vec<Owned> {
    let Some(born) = created(child.as_raw_handle()) else { return Vec::new() };
    let table = parents();
    let mut found = Vec::new();
    let mut open = vec![(child.id(), born, until)];
    while let Some((parent, born, until)) = open.pop() {
        for (pid, _) in table.iter().filter(|(pid, of)| *of == parent && *pid != parent) {
            // SAFETY: plain numbers; the handle is checked.
            let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, 0, *pid) };
            let Some(process) = Owned::new(handle) else { continue };
            if let Some(at) = created(process.0).filter(|at| (born..=until).contains(at)) {
                found.push(process);
                open.push((*pid, at, u64::MAX));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
    use windows_sys::Win32::System::Threading::{WaitForSingleObject, PROCESS_SYNCHRONIZE};

    use super::*;

    const WAITS: &str = "setTimeout(() => {}, 60000)";
    const ENDS_WITHIN_MS: u32 = 10_000;

    #[test]
    fn what_a_program_started_before_it_was_in_its_job_ends_with_it() {
        let script = format!("console.log(require('child_process').spawn(process.execPath, ['-e', '{WAITS}']).pid); {WAITS}");
        let mut child = Command::new("node").args(["-e", &script]).stdout(Stdio::piped()).spawn().expect("node");
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let pid: u32 = line.trim().parse().expect("the pid of what it started");
        // SAFETY: plain numbers; the handle is checked.
        let early = Owned::new(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) }).expect("it runs");
        let job = Job::adopt(&child).expect("a job");
        assert!(started_by(&child, 0).is_empty(), "nothing began before the program itself");
        job.end_with(&child);
        child.wait().unwrap();
        // SAFETY: the handle is open.
        assert_eq!(unsafe { WaitForSingleObject(early.0, ENDS_WITHIN_MS) }, WAIT_OBJECT_0, "it still runs");
    }
}
