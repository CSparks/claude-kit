//! The job tokens of one build, owned by the runner so that its width can grow while cargo runs: cargo takes its tokens
//! from the jobserver its environment names and ignores a job count. A pool of `cores` holds `cores - 1` tokens, as cargo
//! has one of its own. A pool never narrows: cargo keeps a token for as long as it has a job ready. Windows only.
//!
//! `kit-build pool <cores> <ceiling>` serves the Node runner: it prints the value of `CARGO_MAKEFLAGS`, then takes one new
//! width per line of its input until that closes.

use std::io::{self, BufRead, Write};

/// The variable cargo reads its jobserver from.
pub const MAKEFLAGS_ENV: &str = "CARGO_MAKEFLAGS";

#[cfg(windows)]
mod tokens {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Threading::{CreateSemaphoreW, ReleaseSemaphore};

    pub struct Tokens(HANDLE);

    impl Tokens {
        pub fn create(name: &str, free: i32, most: i32) -> Option<Tokens> {
            let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
            // SAFETY: the name is a terminated wide string that lives through the call.
            let handle = unsafe { CreateSemaphoreW(std::ptr::null(), free, most, wide.as_ptr()) };
            (!handle.is_null()).then(|| Tokens(handle))
        }

        pub fn add(&self, count: i32) {
            // SAFETY: the handle is open for as long as `self`.
            unsafe { ReleaseSemaphore(self.0, count, std::ptr::null_mut()) };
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
    pub struct Tokens;

    impl Tokens {
        pub fn create(_name: &str, _free: i32, _most: i32) -> Option<Tokens> {
            None
        }

        pub fn add(&self, _count: i32) {}
    }
}

pub struct JobPool {
    tokens: tokens::Tokens,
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

    /// Widens to `cores`, at most the ceiling.
    pub fn grow(&mut self, cores: i64) {
        let cores = cores.min(self.ceiling);
        if cores > self.cores {
            self.tokens.add(i32::try_from(cores - self.cores).unwrap_or(0));
            self.cores = cores;
        }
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
            pool.grow(cores);
        }
    }
    0
}
