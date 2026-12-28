//! A Windows job object holding one program and what it starts, so the limit can end all of it, a process whose parent has
//! already exited included.
//!
//! The program runs from its start on and enters the job right after it. Started suspended it would wait for ever when
//! this process ended before letting it run. What it started before it was in the job is found by its parent instead.

use std::os::windows::io::AsRawHandle;
use std::process::Child;
use std::time::SystemTime;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_BREAKAWAY_OK, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE};

use crate::process_table;
use crate::process_table::windows::{times_of, Owned};

/// 1970-01-01 in the 100 ns steps since 1601 that Windows counts in.
const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
const NS_PER_TICK: u128 = 100;

/// Closing its handle ends nothing, unless [`Job::ends_when_closed`] says so.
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
        // SAFETY: both handles are open.
        let held = set_limits(&handle, JOB_OBJECT_LIMIT_BREAKAWAY_OK) && unsafe { AssignProcessToJobObject(handle.0, child.as_raw_handle()) != 0 };
        held.then(|| Job { handle, holds_from: now_ticks() })
    }

    /// Whether every process in the job ends when its handle closes, which the system does too when this process ends.
    pub(super) fn ends_when_closed(&self, ends: bool) {
        set_limits(&self.handle, JOB_OBJECT_LIMIT_BREAKAWAY_OK | if ends { JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE } else { 0 });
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

/// Sets the limits of a job to `flags` alone.
fn set_limits(job: &Owned, flags: u32) -> bool {
    // SAFETY: the structure is plain numbers, for which zero means unset.
    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    limits.BasicLimitInformation.LimitFlags = flags;
    let Ok(size) = u32::try_from(std::mem::size_of_val(&limits)) else { return false };
    // SAFETY: the pointer and size describe `limits`, which outlives the call; the handle is open.
    unsafe { SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, std::ptr::from_ref(&limits).cast(), size) != 0 }
}

fn now_ticks() -> u64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    UNIX_EPOCH_TICKS + u64::try_from(since.as_nanos() / NS_PER_TICK).unwrap_or(0)
}

fn created(process: HANDLE) -> Option<u64> {
    times_of(process).map(|times| times.made)
}

/// What `child` started before `until`, and all that came of it. A process older than its parent only has the id of an
/// earlier one.
fn started_by(child: &Child, until: u64) -> Vec<Owned> {
    let Some(born) = created(child.as_raw_handle()) else { return Vec::new() };
    let table = process_table::rows().unwrap_or_default();
    let mut found = Vec::new();
    let mut open = vec![(child.id(), born, until)];
    while let Some((parent, born, until)) = open.pop() {
        for row in table.iter().filter(|row| row.parent == parent && row.pid != parent) {
            // SAFETY: plain numbers; the handle is checked.
            let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, 0, row.pid) };
            let Some(process) = Owned::new(handle) else { continue };
            if let Some(at) = created(process.0).filter(|at| (born..=until).contains(at)) {
                found.push(process);
                open.push((row.pid, at, u64::MAX));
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
