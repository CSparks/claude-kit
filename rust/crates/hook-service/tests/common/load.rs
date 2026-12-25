//! Callers that ask at once, and what that costs.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Barrier;
use std::thread;
use std::time::{Duration, Instant};

pub const CALLERS: [usize; 4] = [1, 4, 20, 40];

/// The threads this process has and the processor time it used.
#[cfg(windows)]
mod machine {
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, GetProcessTimes};

    pub fn threads() -> usize {
        // SAFETY: the entry states its own size, and the snapshot is closed once.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut found = Process32FirstW(snapshot, &mut entry);
            while found != 0 && entry.th32ProcessID != GetCurrentProcessId() {
                found = Process32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
            if found == 0 { 0 } else { entry.cntThreads as usize }
        }
    }

    pub fn cpu() -> Duration {
        let ticks = |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
        // SAFETY: four structures of plain numbers, and the handle of this process needs no closing.
        let (kernel, user) = unsafe {
            let mut times: [FILETIME; 4] = std::mem::zeroed();
            let [made, ended, kernel, user] = &mut times;
            GetProcessTimes(GetCurrentProcess(), made, ended, kernel, user);
            (times[2], times[3])
        };
        Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
    }
}

#[cfg(not(windows))]
mod machine {
    pub fn threads() -> usize {
        0
    }

    pub fn cpu() -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

pub struct Level {
    /// Milliseconds from the request to the answer, sorted.
    waited: Vec<f64>,
    unanswered: usize,
    threads: usize,
    cpu: Duration,
    whole: Duration,
}

/// Every caller sends its next request `pause` after the last answer.
pub fn level(callers: usize, requests: usize, pause: Duration, ask: impl Fn(usize, usize) -> bool + Sync) -> Level {
    let (start, over) = (Barrier::new(callers + 1), AtomicBool::new(false));
    let unanswered = AtomicUsize::new(0);
    let idle = machine::threads();
    let mut found = Level { waited: Vec::new(), unanswered: 0, threads: 0, cpu: machine::cpu(), whole: Duration::ZERO };
    thread::scope(|scope| {
        let (start, over, unanswered, ask) = (&start, &over, &unanswered, &ask);
        let asking: Vec<_> = (0..callers)
            .map(|caller| {
                scope.spawn(move || {
                    start.wait();
                    let timed = |turn| {
                        let started = Instant::now();
                        unanswered.fetch_add(usize::from(!ask(caller, turn)), Ordering::Relaxed);
                        let waited = started.elapsed().as_secs_f64() * 1e3;
                        thread::sleep(pause);
                        waited
                    };
                    (0..requests / callers).map(timed).collect::<Vec<f64>>()
                })
            })
            .collect();
        let peak = scope.spawn(move || {
            let mut peak = 0;
            while !over.load(Ordering::Relaxed) {
                peak = peak.max(machine::threads());
                thread::sleep(Duration::from_millis(1));
            }
            peak
        });
        start.wait();
        let started = Instant::now();
        found.waited = asking.into_iter().flat_map(|caller| caller.join().unwrap()).collect();
        found.whole = started.elapsed();
        over.store(true, Ordering::Relaxed);
        found.threads = peak.join().unwrap().saturating_sub(idle + callers + 1);
    });
    found.cpu = machine::cpu() - found.cpu;
    found.unanswered = unanswered.into_inner();
    found.waited.sort_by(f64::total_cmp);
    found
}

pub fn print(what: &str, callers: usize, level: &Level) {
    let (count, at) = (level.waited.len(), |part: f64| level.waited[((level.waited.len() as f64 * part) as usize).min(level.waited.len() - 1)]);
    println!(
        "{what:<8} {callers:>3} callers: median {:>6.2}, p90 {:>6.2}, p99 {:>6.2}, max {:>7.2} ms; {:>4} threads at the peak; {:>5.2} ms CPU a request, {:>4.1} cores busy; {:>5.0} requests/s; {} unanswered",
        at(0.5),
        at(0.9),
        at(0.99),
        at(1.0),
        level.threads,
        level.cpu.as_secs_f64() * 1e3 / count as f64,
        level.cpu.as_secs_f64() / level.whole.as_secs_f64(),
        count as f64 / level.whole.as_secs_f64(),
        level.unanswered
    );
}
