use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Barrier;
use std::time::Instant;

use kit_store::block_triage::{triage_text, TRIAGE_LINE, TRIAGE_SHORT};
use kit_store::dispatch::turn_text::{calls_of, turn_of};
use kit_store::transcript::{read, FIRST_READ_BUDGET_MS};
use serde_json::{json, Value};

fn file(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("kit-reader-{name}-{}.jsonl", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

fn append(path: &PathBuf, bytes: &[u8]) {
    OpenOptions::new().create(true).append(true).open(path).expect("open").write_all(bytes).expect("write");
}

fn lines(rows: &[Value]) -> String {
    rows.iter().map(|row| format!("{row}\n")).collect()
}

fn user(at: &str, text: &str) -> Value {
    json!({ "type": "user", "timestamp": at, "message": { "content": text } })
}

fn assistant(content: Value) -> Value {
    json!({ "type": "assistant", "timestamp": "2026-01-02T03:00:00.000Z", "message": { "content": content } })
}

fn session() -> Vec<Value> {
    vec![
        user("2026-01-02T01:00:00.000Z", "start KIT-T1"),
        assistant(json!([{ "type": "tool_use", "id": "s", "name": "Skill", "input": { "skill": "superpowers:brainstorming" } }])),
        assistant(json!("landed abcdef1234")),
        assistant(json!([{ "type": "tool_use", "id": "a", "name": "Agent", "input": { "prompt": "fix KIT-T2 and T3" } }])),
        user("2026-01-02T02:00:00.000Z", "now do it"),
        assistant(json!([{ "type": "text", "text": "working" }, { "type": "tool_use", "id": "b", "name": "Bash", "input": { "command": "ls", "description": "x" } }])),
        user("2026-01-02T02:00:01.000Z", "<system-reminder>r</system-reminder>"),
        assistant(json!("done 1234abcdef")),
    ]
}

/// What the hooks ask of a digest, as one value.
fn answers(digest: &kit_store::transcript::Digest) -> (String, String, Vec<String>, Vec<String>, String, Vec<String>) {
    let turn = turn_of(digest, None, false).expect("turn");
    let calls = calls_of(digest, &["Bash", "Agent"]).into_iter().map(|c| c.input.to_string()).collect();
    let mut ids: Vec<String> = digest.named_ids.iter().chain(&digest.dispatched_ids).cloned().collect();
    ids.sort();
    let shas = digest.shas_named_before().to_vec();
    (turn.last_user, turn.prose, calls, ids, digest.skill.clone(), shas)
}

#[test]
fn pieces_appended_answer_as_one_read_does() {
    let text = lines(&session());
    let whole = file("whole");
    append(&whole, text.as_bytes());
    let once = answers(&read(&whole.to_string_lossy()).expect("read").digest);
    assert_eq!(once.0, "now do it");
    assert_eq!(once.1, "working\n\ndone 1234abcdef");
    assert_eq!(once.2, [r#"{"command":"ls"}"#]);
    assert_eq!(once.3, ["KIT-T1", "KIT-T2", "KIT-T2", "KIT-T3"]);
    assert_eq!(once.4, "superpowers:brainstorming");
    assert_eq!(once.5, ["abcdef1234"]);
    // Cuts inside a line, on a line end and one byte apart.
    let newline = text.find('\n').expect("a line") + 1;
    for cuts in [vec![10, newline, newline + 1], vec![text.len() / 3, text.len() / 2, text.len() - 5]] {
        let path = file(&format!("pieces{}", cuts[0]));
        let mut from = 0;
        for cut in cuts.into_iter().chain([text.len()]) {
            append(&path, &text.as_bytes()[from..cut]);
            from = cut;
            read(&path.to_string_lossy()).expect("read");
        }
        assert_eq!(answers(&read(&path.to_string_lossy()).expect("read").digest), once);
    }
}

#[test]
fn only_the_new_part_is_read_and_a_changed_file_is_read_again() {
    let path = file("grow");
    let name = path.to_string_lossy().into_owned();
    let first = lines(&session());
    append(&path, first.as_bytes());
    assert_eq!(read(&name).expect("read").bytes_read, first.len() as u64);
    assert_eq!(read(&name).expect("read").bytes_read, 0);
    let more = lines(&[user("2026-01-02T03:00:00.000Z", "and now this")]);
    append(&path, more.as_bytes());
    let grown = read(&name).expect("read");
    assert_eq!(grown.bytes_read, more.len() as u64);
    assert_eq!(grown.digest.entries.len(), 1, "a new prompt drops the turn before it");
    assert_eq!(grown.digest.earlier_reply.as_deref(), Some("done 1234abcdef"));
    // Replaced by longer text at the same path, then by shorter.
    let other = lines(&[user("2026-01-02T04:00:00.000Z", &"x".repeat(first.len() * 2))]);
    std::fs::write(&path, &other).expect("write");
    assert_eq!(read(&name).expect("read").bytes_read, other.len() as u64);
    let short = lines(&[user("2026-01-02T05:00:00.000Z", "short")]);
    std::fs::write(&path, &short).expect("write");
    let again = read(&name).expect("read");
    assert_eq!(again.bytes_read, short.len() as u64);
    assert!(again.digest.named_ids.is_empty());
}

/// Several agent results arrive at once, each after the transcript grew.
#[test]
fn calls_at_the_same_moment_read_the_file_once() {
    const CALLS: usize = 8;
    let path = file("together");
    let name = path.to_string_lossy().into_owned();
    let row = lines(&[assistant(json!([{ "type": "text", "text": "word ".repeat(200) }]))]);
    append(&path, row.repeat(2_000).as_bytes());
    read(&name).expect("read");
    append(&path, row.as_bytes());
    let start = Barrier::new(CALLS);
    let one = || {
        start.wait();
        read(&name).expect("read").bytes_read
    };
    let bytes: u64 = std::thread::scope(|scope| {
        let calls: Vec<_> = (0..CALLS).map(|_| scope.spawn(one)).collect();
        calls.into_iter().map(|call| call.join().expect("a reader")).sum()
    });
    assert_eq!(bytes, row.len() as u64);
    let _ = std::fs::remove_file(path);
}

#[test]
fn the_triage_rule_is_short_once_a_user_entry_held_it() {
    let path = file("triage");
    let name = path.to_string_lossy().into_owned();
    assert_eq!(triage_text(&name), TRIAGE_LINE, "no transcript");
    append(&path, lines(&[assistant(json!([{ "type": "text", "text": TRIAGE_LINE }]))]).as_bytes());
    assert_eq!(triage_text(&name), TRIAGE_LINE, "the agent quoting it is not the rule being shown");
    append(&path, lines(&[user("2026-01-02T03:00:00.000Z", TRIAGE_LINE)]).as_bytes());
    assert_eq!(triage_text(&name), TRIAGE_SHORT);
    append(&path, lines(&[user("2026-01-02T04:00:00.000Z", "a new prompt")]).as_bytes());
    assert_eq!(triage_text(&name), TRIAGE_SHORT, "a later prompt does not forget it");
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_long_transcript_is_first_read_within_its_budget() {
    let path = file("long");
    let row = lines(&[assistant(json!([{ "type": "text", "text": "word KIT-T9 ".repeat(100) }]))]);
    append(&path, row.repeat(15_000_000 / row.len()).as_bytes());
    let started = Instant::now();
    let reading = read(&path.to_string_lossy()).expect("read");
    let took = started.elapsed().as_millis() as u64;
    println!("first read of {} bytes: {took} ms", reading.bytes_read);
    // A debug build is several times slower than the service's.
    let budget = if cfg!(debug_assertions) { FIRST_READ_BUDGET_MS * 10 } else { FIRST_READ_BUDGET_MS };
    assert!(took <= budget, "{took} ms");
    let _ = std::fs::remove_file(path);
}
