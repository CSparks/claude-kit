//! The job tokens of one build, owned by the runner so that its width can change while cargo runs: cargo takes its tokens
//! from the jobserver its environment names and ignores a job count. A pool of `cores` holds `cores - 1` tokens, as cargo
//! has one of its own. Windows only.
//!
//! `kit-build pool <cores> <ceiling>` serves the Node runner: it prints the value of `CARGO_MAKEFLAGS`, then takes one new
//! width per line of its input until that closes.

use std::io::{self, BufRead, Write};

/// The variable cargo reads its jobserver from.
pub const MAKEFLAGS_ENV: &str = "CARGO_MAKEFLAGS";

#[cfg(windows)]
mod tokens {
    use std::sync::Arc;
    use std::thread;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Threading::{CreateSemaphoreW, ReleaseSemaphore, WaitForSingleObject, INFINITE};

    pub struct Tokens(HANDLE);

    // SAFETY: a semaphore handle may be used from every thread.
    unsafe impl Send for Tokens {}
    unsafe impl Sync for Tokens {}

    impl Tokens {
        pub fn create(name: &str, free: i32, most: i32) -> Option<Arc<Tokens>> {
            let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
            // SAFETY: the name is a terminated wide string that lives through the call.
            let handle = unsafe { CreateSemaphoreW(std::ptr::null(), free, most, wide.as_ptr()) };
            (!handle.is_null()).then(|| Arc::new(Tokens(handle)))
        }

        pub fn add(&self, count: i32) {
            // SAFETY: the handle is open for as long as `self`.
            unsafe { ReleaseSemaphore(self.0, count, std::ptr::null_mut()) };
        }

        /// Takes `count` tokens back, each as cargo gives it up.
        pub fn take_back(self: Arc<Tokens>, count: i64) {
            thread::spawn(move || {
                for _ in 0..count {
                    // SAFETY: the thread holds the handle open.
                    unsafe { WaitForSingleObject(self.0, INFINITE) };
                }
            });
        }
    }

    impl Drop for Tokens {
        fn drop(&mut self) {
            // SAFETY: closed once, here.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(not(windows))]
mod tokens {
    use std::sync::Arc;

    pub struct Tokens;

    impl Tokens {
        pub fn create(_name: &str, _free: i32, _most: i32) -> Option<Arc<Tokens>> {
            None
        }

        pub fn add(&self, _count: i32) {}

        pub fn take_back(self: Arc<Tokens>, _count: i64) {}
    }
}

pub struct JobPool {
    tokens: std::sync::Arc<tokens::Tokens>,
    name: String,
    cores: i64,
    ceiling: i64,
}

impl JobPool {
    /// A pool that starts `cores` wide and can grow to `ceiling`; `None` where there is nothing to grow into or no pool
    /// can be made, and the build then keeps the width it was granted.
    pub fn new(cores: i64, ceiling: i64) -> Option<JobPool> {
        if cores < 1 || ceiling <= cores {
            return None;
        }
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |at| at.as_nanos());
        let name = format!("claude_kit_jobs_{}_{since}", std::process::id());
        let tokens = tokens::Tokens::create(&name, i32::try_from(cores - 1).ok()?, i32::try_from(ceiling - 1).ok()?)?;
        Some(JobPool { tokens, name, cores, ceiling })
    }

    pub fn makeflags(&self) -> String {
        format!("-j --jobserver-fds={0} --jobserver-auth={0}", self.name)
    }

    pub fn cores(&self) -> i64 {
        self.cores
    }

    pub fn ceiling(&self) -> i64 {
        self.ceiling
    }

    pub fn resize(&mut self, cores: i64) {
        let cores = cores.clamp(1, self.ceiling);
        if cores > self.cores {
            self.tokens.add(i32::try_from(cores - self.cores).unwrap_or(0));
        } else if cores < self.cores {
            std::sync::Arc::clone(&self.tokens).take_back(self.cores - cores);
        }
        self.cores = cores;
    }
}

/// `kit-build pool <cores> <ceiling>`.
pub fn serve(args: &[String]) -> i32 {
    let number = |at: usize| args.get(at).and_then(|word| word.parse::<i64>().ok());
    let Some(mut pool) = number(0).zip(number(1)).and_then(|(cores, ceiling)| JobPool::new(cores, ceiling)) else { return 1 };
    let mut out = io::stdout();
    if writeln!(out, "{}", pool.makeflags()).and_then(|()| out.flush()).is_err() {
        return 1;
    }
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        if let Ok(cores) = line.trim().parse() {
            pool.resize(cores);
        }
    }
    0
}
