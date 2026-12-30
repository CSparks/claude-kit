//! A program without a console, as a resident one can be, starts others: none of them gets a console with a window. This
//! program plays all of them, and no test shows a window: a program started plainly would open one on the user's screen.
#![cfg(windows)]

use std::os::windows::process::CommandExt;
use std::process::Command;
use std::ptr::null;

use kit_base::runner::{run_program, Ending, Program};
use kit_base::{start, Env};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Console::{GetConsoleCP, GetConsoleWindow};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, GetExitCodeProcess, WaitForSingleObject, CREATE_NEW_CONSOLE, DETACHED_PROCESS, INFINITE, PROCESS_INFORMATION, STARTF_USESHOWWINDOW, STARTUPINFOW,
};

/// How a started program answers what console it has, clear of the test runner's own exits.
const WINDOWLESS: i32 = 40;
const WINDOW: i32 = 41;
const NO_CONSOLE: i32 = 42;

fn this() -> String {
    std::env::current_exe().expect("this program").to_string_lossy().into_owned()
}

/// The words that have this program play the part `name`, one of the ignored tests below.
fn part(name: &str) -> [&str; 3] {
    ["--exact", name, "--ignored"]
}

const TELLS: &str = "tells_its_console";

fn console() -> i32 {
    // SAFETY: neither call takes anything.
    match unsafe { (GetConsoleCP(), GetConsoleWindow().is_null()) } {
        (0, _) => NO_CONSOLE,
        (_, true) => WINDOWLESS,
        (_, false) => WINDOW,
    }
}

#[test]
#[ignore = "a part of the tests below"]
fn tells_its_console() {
    std::process::exit(console());
}

/// Passes on what a program started by `status` told, from a process that has no console.
fn tell(status: impl FnOnce() -> Option<i32>) {
    assert_eq!(console(), NO_CONSOLE, "the starter has none");
    std::process::exit(status().expect("it answers"));
}

#[test]
#[ignore = "a part of the tests below"]
fn starts_one_hidden() {
    tell(|| start::hidden(this()).args(part(TELLS)).status().expect("it starts").code());
}

#[test]
#[ignore = "a part of the tests below"]
fn starts_one_in_its_console() {
    tell(|| start::in_this_console(this()).args(part(TELLS)).status().expect("it starts").code());
}

#[test]
#[ignore = "a part of the tests below"]
fn runs_one() {
    let env = Env::from_process();
    tell(|| match run_program(&Program { program: &this(), args: &part(TELLS), cwd: ".", env: &env, stdin: None, limit_ms: None }).ending {
        Ending::Exited(code) => code,
        _ => None,
    });
}

#[test]
fn a_program_started_through_the_shared_start_gets_no_window() {
    for starter in ["starts_one_hidden", "starts_one_in_its_console", "runs_one"] {
        let told = Command::new(this()).args(part(starter)).creation_flags(DETACHED_PROCESS).status().expect("it starts");
        assert_eq!(told.code(), Some(WINDOWLESS), "{starter}");
    }
}

/// The question tells a window from none: this one is there and never shown.
#[test]
fn a_console_with_a_window_is_told() {
    let line = format!("\"{}\" {}", this(), part(TELLS).join(" "));
    let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
    let mut told = 0;
    // SAFETY: every pointer is to a value that lives through its call, zero stands for unset in both structures, and each
    // handle is closed once.
    unsafe {
        let mut startup: STARTUPINFOW = std::mem::zeroed();
        startup.cb = size_of::<STARTUPINFOW>() as u32;
        // `wShowWindow` stays 0, which hides the window.
        startup.dwFlags = STARTF_USESHOWWINDOW;
        let mut process: PROCESS_INFORMATION = std::mem::zeroed();
        assert!(CreateProcessW(null(), line.as_mut_ptr(), null(), null(), 0, CREATE_NEW_CONSOLE, null(), null(), &startup, &mut process) != 0);
        WaitForSingleObject(process.hProcess, INFINITE);
        GetExitCodeProcess(process.hProcess, &mut told);
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    assert_eq!(i32::try_from(told), Ok(WINDOW));
}
