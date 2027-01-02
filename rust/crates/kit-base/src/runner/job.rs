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
    AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_BREAKAWAY_OK, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{
    GetProcessId, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};

use crate::process_table;
use crate::process_table::windows::{times_of, Owned};
use crate::process_table::Row;

/// 1970-01-01 in the 100 ns steps since 1601 that Windows counts in.
const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
const NS_PER_TICK: u128 = 100;
/// More processes than one run holds at a time; those past it are listed by the next pass.
const MOST_LISTED: usize = 4096;
/// Passes over a job that keeps a spared process, against one that starts others as it is ended.
const MOST_PASSES: usize = 20;
/// Compiler servers that builds of other writers share, whichever build started them.
const SHARED_SERVERS: [&str; 2] = ["mspdbsrv.exe", "sccache.exe"];

/// Closing its handle ends nothing, unless [`Job::ends_when_closed`] says so.
pub(super) struct Job {
    handle: Owned,
    /// From then on whatever the program starts is in the job.
    holds_from: u64,
    /// The limits it always has.
    flags: u32,
}

/// What the system fills with the ids of a job's processes.
#[repr(C)]
struct IdList {
    assigned: u32,
    listed: u32,
    ids: [usize; MOST_LISTED],
}

impl Job {
    /// Puts `child` in a job of its own, which a process leaves only when that process asks to when it starts another.
    /// `None` when the system gives no job.
    pub(super) fn adopt(child: &Child) -> Option<Job> {
        Job::with(child, JOB_OBJECT_LIMIT_BREAKAWAY_OK)
    }

    /// The same with a job that no process leaves. The shells of MSYS ask to leave every job that lets them.
    pub(super) fn closed(child: &Child) -> Option<Job> {
        Job::with(child, 0)
    }

    fn with(child: &Child, flags: u32) -> Option<Job> {
        // SAFETY: null attributes and name ask for an unnamed job.
        let handle = Owned::new(unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) })?;
        // SAFETY: both handles are open.
        let held = set_limits(&handle, flags) && unsafe { AssignProcessToJobObject(handle.0, child.as_raw_handle()) != 0 };
        held.then(|| Job { handle, holds_from: now_ticks(), flags })
    }

    /// Whether every process in the job ends when its handle closes, which the system does too when this process ends.
    pub(super) fn ends_when_closed(&self, ends: bool) {
        set_limits(&self.handle, self.flags | if ends { JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE } else { 0 });
    }

    /// Ends every process of the job, and what `child` started before it was in, and gives those it told to end. A shared
    /// compiler server goes on.
    pub(super) fn end_naming(&self, child: &Child) -> Vec<Row> {
        let early = started_by(child, self.holds_from);
        let mut told: Vec<Row> = Vec::new();
        for _ in 0..MOST_PASSES {
            let table = process_table::rows().unwrap_or_default();
            // SAFETY: the handles are open.
            let ids = self.ids().into_iter().chain(early.iter().map(|process| unsafe { GetProcessId(process.0) }));
            let mut found: Vec<Row> = Vec::new();
            for row in ids.filter_map(|pid| table.iter().find(|row| row.pid == pid)) {
                if !found.contains(row) && !told.contains(row) {
                    found.push(row.clone());
                }
            }
            let (spared, ending): (Vec<Row>, Vec<Row>) = found.into_iter().partition(is_shared_server);
            if spared.is_empty() {
                // SAFETY: the handle is this job's.
                unsafe { TerminateJobObject(self.handle.0, 1) };
                for process in &early {
                    // SAFETY: the handle is open.
                    unsafe { TerminateProcess(process.0, 1) };
                }
                told.extend(ending);
                break;
            }
            if ending.is_empty() {
                break;
            }
            for row in &ending {
                self.end_one(row.pid, &early);
            }
            told.extend(ending);
        }
        told
    }

    /// Ends `pid` if it is still one of this run's: an id given out again names a process of another job.
    fn end_one(&self, pid: u32, early: &[Owned]) {
        // SAFETY: plain numbers; the handle is checked.
        let opened = Owned::new(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, 0, pid) });
        let Some(process) = opened else { return };
        let mut inside = 0;
        // SAFETY: both handles are open and the answer has a place.
        let in_job = unsafe { IsProcessInJob(process.0, self.handle.0, &mut inside) } != 0 && inside != 0;
        // SAFETY: the handles are open.
        if in_job || early.iter().any(|held| unsafe { GetProcessId(held.0) } == pid) {
            // SAFETY: the handle is open.
            unsafe { TerminateProcess(process.0, 1) };
        }
    }

    /// The ids of the processes in the job and in the jobs inside it.
    fn ids(&self) -> Vec<u32> {
        let mut list = Box::new(IdList { assigned: 0, listed: 0, ids: [0; MOST_LISTED] });
        let Ok(size) = u32::try_from(size_of::<IdList>()) else { return Vec::new() };
        // A list too long for the room is filled as far as it goes, so the answer is read either way.
        // SAFETY: the pointer and size describe `list`, which outlives the call; the handle is this job's.
        unsafe { QueryInformationJobObject(self.handle.0, JobObjectBasicProcessIdList, std::ptr::from_mut(&mut *list).cast(), size, std::ptr::null_mut()) };
        let listed = usize::try_from(list.listed).map_or(0, |listed| listed.min(MOST_LISTED));
        list.ids[..listed].iter().filter_map(|id| u32::try_from(*id).ok()).collect()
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

fn is_shared_server(row: &Row) -> bool {
    SHARED_SERVERS.iter().any(|server| row.name.eq_ignore_ascii_case(server))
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
    use windows_sys::Win32::System::Threading::{WaitForSingleObject, PROCESS_SET_QUOTA, PROCESS_SYNCHRONIZE};

    use super::*;

    const WAITS: &str = "setTimeout(() => {}, 60000)";
    const ENDS_WITHIN_MS: u32 = 10_000;

    /// A copy of `ping` under the name of a shared compiler server stands for one.
    #[test]
    fn a_closed_job_names_what_it_ends_and_leaves_a_shared_server() {
        let folder = std::env::temp_dir().join(format!("kit-job-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let server = folder.join(SHARED_SERVERS[0]);
        let system = std::env::var("SystemRoot").expect("the system folder");
        std::fs::copy(format!("{system}\\System32\\PING.EXE"), &server).unwrap();
        let script = format!(
            "const c = require('child_process'); const a = c.spawn({:?}, ['-n', '60', '127.0.0.1'], {{ stdio: 'ignore', detached: true }}); const b = c.spawn(process.execPath, ['-e', '{WAITS}']); \
             process.stdin.once('data', () => console.log(a.pid + ' ' + b.pid)); {WAITS}",
            server.to_string_lossy()
        );
        let mut child = Command::new("node").args(["-e", &script]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("node");
        let job = Job::closed(&child).expect("a job");
        std::io::Write::write_all(child.stdin.as_mut().unwrap(), b"now\n").unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let pids: Vec<u32> = line.split_whitespace().map(|pid| pid.parse().expect("a pid")).collect();
        // SAFETY: plain numbers; the handles are checked.
        let [kept, other] = [pids[0], pids[1]].map(|pid| Owned::new(unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE | PROCESS_SET_QUOTA, 0, pid) }).expect("it runs"));
        // A build wrapper puts what it starts in a job inside the run's.
        // SAFETY: null attributes and name ask for an unnamed job.
        let inner = Owned::new(unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) }).expect("a job inside");
        // SAFETY: both handles are open.
        assert_ne!(unsafe { AssignProcessToJobObject(inner.0, other.0) }, 0);

        let told: Vec<u32> = job.end_naming(&child).iter().map(|row| row.pid).collect();
        child.wait().unwrap();
        // SAFETY: the handles are open.
        let [kept_ended, other_ended] = [(&kept, 0), (&other, ENDS_WITHIN_MS)].map(|(process, within)| unsafe { WaitForSingleObject(process.0, within) } == WAIT_OBJECT_0);
        // SAFETY: the handle is open.
        unsafe { TerminateProcess(kept.0, 0) };
        // SAFETY: as above.
        unsafe { WaitForSingleObject(kept.0, ENDS_WITHIN_MS) };
        std::fs::remove_dir_all(&folder).ok();
        assert!(!kept_ended && other_ended, "server ended: {kept_ended}, other ended: {other_ended}");
        assert!(told.contains(&child.id()) && told.contains(&pids[1]) && !told.contains(&pids[0]), "{told:?}");
    }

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
