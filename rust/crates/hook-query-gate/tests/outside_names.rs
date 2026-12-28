//! A file the command names through the temp variable or a loop over written-out words is judged by where it is.

use hook_core::testing::{TempDir, TestCall};
use hook_query_gate::JUDGE as CHECK;
use serde_json::json;

/// This crate's folder: inside an adopted repository.
const REPO: &str = env!("CARGO_MANIFEST_DIR");

/// `C:\a` as Git Bash writes it, `/c/a`.
fn posix(path: &str) -> String {
    let slashed = path.replace('\\', "/");
    match slashed.split_once(":/") {
        Some((drive, rest)) => format!("/{}/{rest}", drive.to_ascii_lowercase()),
        None => slashed,
    }
}

fn refused(temp: &TempDir, folder: &str, command: &str) -> bool {
    let call = TestCall::new(json!({
        "hook_event_name": "PreToolUse", "tool_name": "Bash", "session_id": "S1", "cwd": REPO,
        "tool_input": { "command": command },
    }))
    .cwd(REPO)
    .env("TEMP", folder)
    .env("CLAUDE_KIT_SEARCH_LOG_DIR", &temp.path("log"))
    .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"));
    let refusal = call.run(CHECK).expect("never a fault").refusal;
    if let Some(said) = &refusal {
        println!("{command}\n  {}", said.trim().lines().next().unwrap_or(""));
    }
    refusal.is_some()
}

#[test]
fn a_file_under_the_temp_variable_is_outside_every_repo() {
    let temp = TempDir::new("query-gate-temp");
    temp.write("out/run.txt", "x\n");
    let outside = temp.path("out");
    for read in ["tail -n 5 \"$TEMP/run.txt\"", "grep -n FAILED \"${TEMP}/run.txt\""] {
        assert!(!refused(&temp, &outside, read), "{read}");
        for inside in [REPO.to_string(), posix(REPO)] {
            assert!(refused(&temp, &inside, read), "the variable holds a repository's folder: {read}");
        }
    }
    for inside in [REPO.to_string(), posix(REPO)] {
        assert!(refused(&temp, &inside, "grep -rn fn \"$TEMP/src\""), "a tree under {inside}");
    }
    temp.write("repo/.git/HEAD", "ref: refs/heads/main\n");
    temp.write("repo/.git/objects/info/packs", "");
    temp.write("repo/.git/refs/heads/.keep", "");
    temp.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    temp.write("repo/a.txt", "x\n");
    let written_out = format!("tail -n 5 {}", posix(&temp.path("repo/a.txt")));
    assert!(refused(&temp, &outside, &written_out), "the same file by its path");
    assert!(refused(&temp, &outside, "tail -n 5 \"$TEMP/../repo/a.txt\""), "a climb into a repository");
    for changed in ["TEMP=src; tail -n 5 \"$TEMP/run.txt\"", "eval \"$X\"; tail -n 5 \"$TEMP/run.txt\"", "tail -n 5 \"$OTHER/run.txt\""] {
        assert!(refused(&temp, &outside, changed), "{changed}");
    }
}

#[test]
fn a_repository_file_written_the_git_bash_way_is_inside_it() {
    let temp = TempDir::new("query-gate-posix");
    let file = format!("{}/src/lib.rs", posix(REPO));
    let outside = temp.path("");
    for read in [format!("tail -n 5 {file}"), format!("cd src; tail -n 5 {file}"), format!("cd \"{}\"; tail -n 5 {file}", posix(&outside))] {
        assert!(refused(&temp, &outside, &read), "{read}");
    }
}

#[test]
fn a_loop_over_written_out_files_outside_every_repo_is_read() {
    let temp = TempDir::new("query-gate-loop");
    temp.write("out/a.txt", "x\n");
    temp.write("out/b.txt", "x\n");
    let outside = posix(&temp.path("out"));
    let run = |command: &str| refused(&temp, &temp.path("out"), command);
    for read in [
        format!("for f in a b; do tail -n 5 {outside}/$f.txt; done"),
        format!("for f in {outside}/a.txt {outside}/b.txt; do tail -n 5 $f; done"),
        format!("for f in {outside}/a.txt {outside}/b.txt; do grep -c FAILED \"$f\"; done"),
        "for f in a b; do tail -n 5 \"$TEMP/${f}.txt\"; done".to_string(),
    ] {
        assert!(!run(&read), "{read}");
    }
    let source = format!("{}/src/lib.rs", posix(REPO));
    for read in [
        format!("for f in {outside}/a.txt {source}; do grep -c FAILED \"$f\"; done"),
        format!("for f in {outside}/a.txt src/lib.rs; do grep -c fn $f; done"),
        format!("for f in {outside}/a.txt; do f={source}; grep -c fn $f; done"),
        format!("for f in {outside}/a.txt; do read -r f < list; grep -c fn $f; done"),
        format!("for f in {outside}/a.txt; do eval $X; grep -c fn $f; done"),
        format!("for f in {outside}/*.txt; do grep -c fn $f; done"),
        format!("for f in a; do tail -n 5 {outside}/$f/$g.txt; done"),
        "for f in a b; do tail -n 5 src/$f.rs; done".to_string(),
    ] {
        assert!(run(&read), "{read}");
    }
}
