//! The program runner and the ISO time helpers.

mod common;

use std::io::ErrorKind;
use std::time::{Duration, Instant};

use common::Scratch;
use kit_base::iso_time::{date_parse, iso_string};
use kit_base::process_info::process_info;
use kit_base::runner::{run_program, Ending, Program, Ran};
use kit_base::Env;
use serde_json::json;

/// Starts a child of its own that keeps the output open, prints its pid and then does what `input` says.
const TREE: &str = "const c = require('child_process').spawn(process.execPath, ['-e', 'setTimeout(() => {}, 60000)'], \
    { stdio: 'inherit', detached: process.platform === 'win32' }); c.unref(); console.log(c.pid);";

fn node(script: &str, stdin: Option<&[u8]>, limit_ms: u64) -> Ran {
    let scratch = Scratch::new();
    let env = Env::from_process();
    run_program(&Program { program: "node", args: &["-e", script], cwd: &scratch.path(), env: &env, stdin, limit_ms: Some(limit_ms) })
}

#[test]
fn status_and_both_outputs_come_back() {
    let script = "process.stdin.on('data', (d) => process.stdout.write(d)); \
        process.stdin.on('end', () => { process.stderr.write('e'); process.exitCode = 3; });";
    let ran = node(script, Some(b"in and out"), 30_000);
    assert_eq!(ran.ending, Ending::Exited(Some(3)));
    assert_eq!((ran.stdout.as_slice(), ran.stderr.as_slice()), (&b"in and out"[..], &b"e"[..]));
    assert!(!ran.succeeded());
    assert!(node("", None, 30_000).succeeded());
    let big = vec![b'x'; 1 << 20];
    assert_eq!(node("", Some(&big), 30_000).ending, Ending::Exited(Some(0)), "input it never reads");
}

#[test]
fn a_program_that_is_not_there_is_not_started() {
    let env = Env::from_process();
    let ran = run_program(&Program { program: "no-such-program-kit", args: &[], cwd: ".", env: &env, stdin: None, limit_ms: None });
    assert_eq!(ran.ending, Ending::NotStarted(ErrorKind::NotFound));
}

/// The limit stops the program and what it started, whether the program itself still runs or only its child does.
#[test]
fn the_time_limit_stops_the_whole_tree() {
    for stays in ["setTimeout(() => {}, 60000);", ""] {
        let started = Instant::now();
        let ran = node(&format!("{TREE}{stays}"), None, 4_000);
        assert_eq!(ran.ending, Ending::TimedOut, "{stays:?}");
        assert!(started.elapsed() < Duration::from_secs(30), "{:?}", started.elapsed());
        let pid: u32 = String::from_utf8_lossy(&ran.stdout).trim().parse().expect("the child's pid");
        std::thread::sleep(Duration::from_millis(500));
        assert!(process_info(pid, ".", &Env::from_process()).is_none(), "the child of {stays:?} still runs");
    }
}

const ENDS_AFTER_MS: &str = "KIT_TEST_ENDS_AFTER_MS";

#[test]
#[ignore = "a_starter_that_ends_leaves_no_program_waiting runs it as a process of its own"]
fn starts_several_and_ends() {
    let Some(ms) = std::env::var(ENDS_AFTER_MS).ok().and_then(|ms| ms.parse().ok()) else { return };
    let starts: Vec<_> = (0..4).map(|_| std::thread::spawn(|| node("process.stdin.resume();", Some(b"[]"), 30_000))).collect();
    std::thread::sleep(Duration::from_millis(ms));
    drop(starts);
    std::process::exit(0);
}

/// The starter ends while its programs are being started: each of them finds its input closed and ends as well. At most 8
/// programs of 2 starters, and 6 looks at what is left; the last look ends whatever is.
#[cfg(windows)]
#[test]
fn a_starter_that_ends_leaves_no_program_waiting() {
    let starter = |ms: u64| {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        let mut child = command.args(["starts_several_and_ends", "--exact", "--ignored"]).env(ENDS_AFTER_MS, ms.to_string()).spawn().unwrap();
        child.wait().unwrap();
        format!("$_.ParentProcessId -eq {}", child.id())
    };
    let ours = [20, 80].map(starter).join(" -or ");
    let left = |then: &str| {
        let list = format!("Get-CimInstance Win32_Process -Filter \"Name='node.exe'\" | Where-Object {{ ({ours}) -and $_.CommandLine -like '*process.stdin.resume*' }} | ForEach-Object {{ $_.ProcessId; {then} }}");
        let looked = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &list]).output().unwrap();
        String::from_utf8_lossy(&looked.stdout).split_whitespace().collect::<Vec<_>>().join(" ")
    };
    for _ in 0..5 {
        std::thread::sleep(Duration::from_secs(2));
        if left("").is_empty() {
            return;
        }
    }
    panic!("still there, and ended by this test: {}", left("Stop-Process -Id $_.ProcessId -Force"));
}

/// A program that ends in time keeps what it left running.
#[test]
fn a_child_left_behind_in_time_is_not_stopped() {
    let script = "const c = require('child_process').spawn(process.execPath, ['-e', 'setTimeout(() => {}, 8000)'], \
        { stdio: 'ignore', detached: true }); c.unref(); console.log(c.pid);";
    let ran = node(script, None, 30_000);
    assert!(ran.succeeded(), "{ran:?}");
    let pid: u32 = String::from_utf8_lossy(&ran.stdout).trim().parse().expect("the child's pid");
    assert!(process_info(pid, ".", &Env::from_process()).is_some(), "the child was stopped");
}

#[test]
fn iso_time_is_nodes_own_both_ways() {
    let stamps = [
        "2026-12-24", "2026-02-31", "2026-12-24T17:39:31Z", "2026-12-24T17:39:31.5Z", "2026-12-24T17:39:31.123456Z",
        "2026-12-24T17:39", "2026-12-24 17:39:31", "2026-12-24T17:39:31+02:00", "2026-12-24T17:39-05:30",
        "2026-12-24T24:00:00Z", "2026-12-24T24:01:00Z", "2026-12-24T17:60Z", "2026-13-01", "2026-12-24T", "soon", "",
    ];
    let instants: [i64; 6] = [0, -1, 1_798_133_971_007, -62_198_755_200_000, 253_402_300_800_000, -62_167_219_200_001];
    let script = "process.env.TZ = 'UTC'; console.log(JSON.stringify([input.stamps.map((s) => { const ms = Date.parse(s); \
        return Number.isNaN(ms) ? null : ms; }), input.instants.map((ms) => new Date(ms).toISOString())]));";
    let theirs = common::node(script, &json!({ "stamps": stamps, "instants": instants }));
    for (i, stamp) in stamps.iter().enumerate() {
        assert_eq!(json!(date_parse(stamp, 0)), theirs[0][i], "{stamp:?}");
    }
    for (i, ms) in instants.iter().enumerate() {
        assert_eq!(json!(iso_string(*ms)), theirs[1][i], "{ms}");
    }
    assert_eq!(date_parse("2026-12-24T17:39", 3600), date_parse("2026-12-24T16:39Z", 0));
    assert_eq!(iso_string(i64::MAX), "");
}
