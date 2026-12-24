//! A Windows job object holding one program and everything it starts, so the limit can end all of it, a process whose
//! parent has already exited included.

use std::io;
use std::os::windows::io::AsRawHandle;
use std::process::Child;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
};
use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

/// Owns the job's handle. Closing it ends nothing: only [`Job::terminate`] does.
pub(super) struct Job(HANDLE);

impl Job {
    /// An empty job that lets a process leave only when that process asks to when it starts another.
    fn new() -> Option<Job> {
        // SAFETY: null attributes and name ask for an unnamed job; the handle is checked and owned by `Job`.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return None;
        }
        let job = Job(handle);
        // SAFETY: the structure is plain numbers, for which zero means unset.
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_BREAKAWAY_OK;
        let size = u32::try_from(std::mem::size_of_val(&limits)).ok()?;
        // SAFETY: the pointer and size describe `limits`, which outlives the call.
        let set = unsafe { SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, std::ptr::from_ref(&limits).cast(), size) };
        (set != 0).then_some(job)
    }

    /// Puts `child`, started suspended, in a job of its own and lets it run, so nothing it starts is outside. `None`
    /// when the system gives no job; an error when the child cannot be resumed.
    pub(super) fn adopt(child: &Child) -> io::Result<Option<Job>> {
        // SAFETY: both handles are open for the length of the call.
        let job = Job::new().filter(|job| unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) } != 0);
        resume(child.id())?;
        Ok(job)
    }

    /// Ends every process in the job.
    pub(super) fn terminate(&self) {
        // SAFETY: the handle is this job's.
        unsafe { TerminateJobObject(self.0, 1) };
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: the handle is this job's and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// Resumes the threads of the process `pid`: the standard library gives no handle to the one it started suspended.
fn resume(pid: u32) -> io::Result<()> {
    // SAFETY: a snapshot of all threads; the handle is checked and closed below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: plain numbers; `dwSize` is set as the call requires.
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = u32::try_from(std::mem::size_of::<THREADENTRY32>()).unwrap_or_default();
    let mut resumed = false;
    // SAFETY: `snapshot` is open and `entry` is a sized entry for the walk to fill.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) };
    while more != 0 {
        if entry.th32OwnerProcessID == pid {
            // SAFETY: the thread handle is checked, used and closed here.
            unsafe {
                let thread = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);
                if !thread.is_null() {
                    resumed |= ResumeThread(thread) != u32::MAX;
                    CloseHandle(thread);
                }
            }
        }
        // SAFETY: as for `Thread32First`.
        more = unsafe { Thread32Next(snapshot, &mut entry) };
    }
    // SAFETY: the snapshot's handle, closed once.
    unsafe { CloseHandle(snapshot) };
    if resumed { Ok(()) } else { Err(io::Error::other("the started program could not be resumed")) }
}
