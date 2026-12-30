//! Work nobody waits for, kept out of the way of the work somebody waits for: on a spinning disk many reads at once hold
//! up every other program.

use crate::Env;

const COUNT: &str = "GIT_CONFIG_COUNT";

/// The disk and the processor serve this thread after all others, until it ends. Programs it starts are not included.
#[cfg(windows)]
pub fn yield_to_others() {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
    // SAFETY: the handle is this thread's own. A refusal leaves the priority as it is.
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}

#[cfg(not(windows))]
pub fn yield_to_others() {}

/// The processor serves this thread after the threads somebody waits for more, until it ends. The disk serves it as before.
#[cfg(windows)]
pub fn step_back() {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
    // SAFETY: the handle is this thread's own. A refusal leaves the priority as it is.
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

#[cfg(not(windows))]
pub fn step_back() {}

/// Every git started with `env` looks at the files of a work tree one by one. By default it uses up to 20 threads.
pub fn git_looks_one_by_one(env: &mut Env) {
    let given = env.non_empty(COUNT).and_then(|count| count.parse::<usize>().ok()).unwrap_or(0);
    env.set(&format!("GIT_CONFIG_KEY_{given}"), "core.preloadIndex");
    env.set(&format!("GIT_CONFIG_VALUE_{given}"), "false");
    env.set(COUNT, &(given + 1).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::git;

    #[test]
    fn git_takes_the_setting_beside_one_already_given() {
        let mut env = Env::from_process();
        env.set(COUNT, "1");
        env.set("GIT_CONFIG_KEY_0", "kit.given");
        env.set("GIT_CONFIG_VALUE_0", "kept");
        git_looks_one_by_one(&mut env);
        let dir = std::env::temp_dir().to_string_lossy().into_owned();
        let of = |key: &str| git(&["config", "--get", key], &dir, &env).trim().to_string();
        assert_eq!((of("core.preloadIndex").as_str(), of("kit.given").as_str()), ("false", "kept"));
    }

    #[cfg(windows)]
    #[test]
    fn the_thread_that_yields_is_the_only_one() {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadPriority};
        // SAFETY: the handle is the calling thread's own.
        let priority = || unsafe { GetThreadPriority(GetCurrentThread()) };
        let before = priority();
        for yields in [yield_to_others, step_back] {
            let yielded = std::thread::spawn(move || {
                yields();
                priority()
            });
            assert!(yielded.join().expect("no panic") < before);
        }
        assert_eq!(priority(), before);
    }
}
