//! What one command costs: the processes it started in all, its time, and how busy the machine was meanwhile.
//!
//! ```text
//! measure <times> <program> [arguments]    one line a run, then the median
//! ```
//!
//! This process joins a job object first, so every descendant is counted however short it lives.

#[cfg(windows)]
mod counted {
    use std::mem::{size_of, zeroed};
    use std::process::{Command, Stdio};
    use std::ptr::null;
    use std::time::Instant;

    use windows_sys::Win32::Foundation::{FILETIME, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation, QueryInformationJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetSystemTimes};

    fn ticks(time: FILETIME) -> u64 {
        u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
    }

    /// The machine's idle ticks and all its ticks so far.
    fn machine() -> (u64, u64) {
        // SAFETY: the three structures are plain numbers the call fills in.
        unsafe {
            let (mut idle, mut kernel, mut user) = (zeroed(), zeroed(), zeroed());
            GetSystemTimes(&mut idle, &mut kernel, &mut user);
            (ticks(idle), ticks(kernel) + ticks(user))
        }
    }

    fn started(job: HANDLE) -> u32 {
        // SAFETY: the buffer is of the type and size the information class names.
        unsafe {
            let mut facts: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = zeroed();
            let size = size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32;
            QueryInformationJobObject(job, JobObjectBasicAccountingInformation, (&raw mut facts).cast(), size, std::ptr::null_mut());
            facts.TotalProcesses
        }
    }

    pub fn run(times: usize, program: &str, args: &[String]) {
        // SAFETY: the job is this process's own and stays open to its end.
        let job = unsafe { CreateJobObjectW(null(), null()) };
        let joined = unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) };
        assert!(joined != 0, "this process could not join a job, so nothing would be counted");
        let mut spent = Vec::new();
        for _ in 0..times {
            let (before, (idle, all), start) = (started(job), machine(), Instant::now());
            let status = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
            let ms = start.elapsed().as_millis();
            let (idle_now, all_now) = machine();
            let busy = 100 - 100 * (idle_now - idle) / (all_now - all).max(1);
            println!("{} processes, {ms} ms, machine {busy} % busy, ended {:?}", started(job) - before, status.map(|s| s.code()));
            spent.push(ms);
        }
        spent.sort_unstable();
        println!("median {} ms of {times}", spent[times / 2]);
    }
}

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(times), Some(program)) = (args.first().and_then(|n| n.parse().ok()).filter(|n| *n > 0), args.get(1)) else {
        eprintln!("usage: measure <times> <program> [arguments]");
        std::process::exit(2);
    };
    counted::run(times, program, &args[2..]);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("measure: counts processes on Windows only");
}
