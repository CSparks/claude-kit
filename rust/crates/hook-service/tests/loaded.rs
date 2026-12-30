//! `kit-hook loaded` beside hooks/service-module/loaded.mjs, which hooks/hooks.json still names: the same words, the same files
//! left behind.

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::thread;

use hook_core::testing::TempDir;
use hook_service::lease::DIR_ENV;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../hooks/service-module/loaded.mjs");

/// What `program` prints for the start of `session`, and the signs it leaves; None when this machine has no such program.
fn told(program: &str, args: &[&str], session: &str) -> Option<(String, Vec<String>)> {
    let dir = TempDir::new("loaded");
    for sign in ["here", "other"] {
        dir.write(&format!("loaded/{sign}"), "");
    }
    let mut child = Command::new(program).args(args).env(DIR_ENV, dir.path("")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    child.stdin.take().unwrap().write_all(format!(r#"{{"hook_event_name":"SessionStart","session_id":"{session}"}}"#).as_bytes()).unwrap();
    let ended = child.wait_with_output().unwrap();
    assert!(ended.status.success(), "{program}");
    let mut left: Vec<String> = fs::read_dir(dir.path("loaded")).unwrap().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    Some((String::from_utf8(ended.stdout).unwrap(), left))
}

#[test]
fn it_says_what_the_script_says() {
    thread::scope(|scope| {
        for (session, left) in [("here", &["other"][..]), ("gone", &["here", "other"])] {
            scope.spawn(move || {
                let ours = told(env!("CARGO_BIN_EXE_kit-hook"), &["loaded"], session).unwrap();
                assert_eq!(ours.1, left);
                assert_eq!(ours.0.contains("KIT GATES OFF"), session == "gone");
                if let Some(theirs) = fs::exists(SCRIPT).unwrap().then(|| told("node", &[SCRIPT], session)).flatten() {
                    assert_eq!(ours, theirs, "{session}");
                }
            });
        }
    });
}
