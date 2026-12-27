//! Holes closed here (DIFFERENCES.md and KIT-T2299): each input that got through, and that ordinary use of the same shape
//! still passes. A process is stopped only when this test started it.

use std::fs;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use kit_base::Env;
use serde_json::json;

use super::{dispatch_target, handback_seen, runtime_publish_guard};

const SETTLE: Duration = Duration::from_millis(100);
const SETTLE_TRIES: usize = 50;

fn matches(folder: &str, windows: bool, line: &str) -> bool {
    let pattern = runtime_publish_guard::stop_patterns(&[folder.to_string()], windows).remove(0);
    // This engine has no POSIX bracket class: the literal backslash stays and the class becomes its white space.
    let pattern = pattern.replace(r"\[:space:]", r"\\\s");
    fancy_regex::Regex::new(&format!("(?i){pattern}")).expect("a pattern").is_match(line).expect("a match")
}

#[test]
fn a_folder_whose_name_begins_like_another_is_not_stopped() {
    for windows in [true, false] {
        for line in ["node /r/abc1/t.mjs", "node /r/abc-old", "node /r/abc.bak/t.mjs", "node /r/ab"] {
            assert!(!matches("/r/abc", windows, line), "{line}");
        }
        assert!(!matches("/r/a.c (1)", windows, "x /r/abc 1/f"));
        assert!(runtime_publish_guard::stop_patterns(&["".into(), "/".into(), "\\".into()], windows).is_empty());
    }
}

#[test]
fn every_command_line_that_names_the_folder_still_matches() {
    for windows in [true, false] {
        for line in ["node /r/abc/t.mjs", "node \"/r/abc\" x", "node '/r/abc'", "node /r/abc", "node /r/abc\\t", "node /r/abc’ x", "node /r/abc --watch", "node /r/abc\tx"] {
            assert!(matches("/r/abc/", windows, line), "{line}");
        }
        assert!(matches("/r/a.c (1)", windows, "x /r/a.c (1)/f"));
    }
}

fn sleeper(folder: &str) -> Child {
    Command::new("node").args(["-e", "setTimeout(() => {}, 60000)", folder]).stdout(Stdio::null()).spawn().expect("node starts")
}

#[test]
fn the_stop_ends_the_folder_s_own_process_and_leaves_the_look_alike() {
    let base = std::env::temp_dir().join(format!("kit-questions-stop-{}", std::process::id())).to_string_lossy().into_owned();
    // A curly quote and a separator of commands: neither is ever read as script text.
    let folder = format!("{base}/it’s; abc");
    let mut own = sleeper(&folder);
    let mut lookalike = sleeper(&format!("{folder}1"));
    let env = Env::from_process();
    runtime_publish_guard::stop_processes_under(std::slice::from_ref(&folder), ".", &env);
    let ended = (0..SETTLE_TRIES).any(|_| {
        thread::sleep(SETTLE);
        own.try_wait().is_ok_and(|status| status.is_some())
    });
    let survived = lookalike.try_wait().is_ok_and(|status| status.is_none());
    for child in [&mut own, &mut lookalike] {
        let _ = child.kill();
        let _ = child.wait();
    }
    assert!(ended && survived, "ended {ended}, the look-alike survived {survived}");
}

#[test]
fn a_network_or_device_path_in_the_tree_tag_is_refused() {
    for path in [r"\\server\share\repo", "//server/share/repo", r"\\?\C:\repo", r"\\.\pipe\x", r"\/server/x"] {
        assert_eq!(dispatch_target::tree_token(&json!({ "prompt": format!("[tree: {path}]") })), "", "{path}");
    }
}

#[test]
fn a_local_path_in_the_tree_tag_is_still_read() {
    for path in [r"D:\dev\repo", "D:/dev/repo", "/home/a//repo"] {
        assert_eq!(dispatch_target::tree_token(&json!({ "prompt": format!("[tree: \"{path}\"]") })), path);
    }
}

fn seen(transcript_line: &str) -> bool {
    seen_when_written(transcript_line, "2026-12-03T00:00:00.000Z")
}

fn seen_when_written(transcript_line: &str, written: &str) -> bool {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("kit-questions-seen-{}-{}", std::process::id(), CALLS.fetch_add(1, Ordering::Relaxed)));
    fs::create_dir_all(&dir).expect("a folder");
    let transcript = dir.join("t.jsonl");
    fs::write(&transcript, transcript_line).expect("a transcript");
    let at = Duration::from_millis(crate::tickets::js_text::date_parse(written).expect("a time") as u64);
    fs::File::options().write(true).open(&transcript).and_then(|file| file.set_modified(std::time::UNIX_EPOCH + at)).expect("its time");
    let root = dir.to_string_lossy().into_owned();
    // A roster's output file is read only from under the Claude home.
    let env = Env::from_pairs([("CLAUDE_HOME", root.as_str())]);
    let job = json!({ "id": "j-1-a", "fin": { "ts": "2026-12-01" } });
    let row = json!({ "outputFile": transcript.to_string_lossy() });
    let found = handback_seen::seen_by_agent(&root, &row, &job, std::slice::from_ref(&job), &env);
    let _ = fs::remove_dir_all(&dir);
    found
}

#[test]
fn a_longer_run_id_is_not_the_run_that_finished() {
    for text in ["read j-1-ab", "read xj-1-a", "read j-1-a-2"] {
        assert!(!seen(&json!({ "timestamp": "2026-12-02", "text": text }).to_string()), "{text}");
    }
}

/// The entry's own time is false here: it shows that the file was not opened.
#[test]
fn only_a_transcript_written_after_the_run_finished_is_searched() {
    let line = json!({ "timestamp": "2026-12-02", "text": "read j-1-a" }).to_string();
    assert!(!seen_when_written(&line, "2026-11-30T23:59:00.000Z"));
    assert!(seen_when_written(&line, "2026-12-01T00:00:00.000Z"), "written as the run finished");
}

#[test]
fn the_run_named_whole_still_counts_as_seen() {
    for text in ["read j-1-a now", "line\nj-1-a.json", "runs/j-1-a"] {
        assert!(seen(&json!({ "timestamp": "2026-12-02", "text": text }).to_string()), "{text}");
    }
}
