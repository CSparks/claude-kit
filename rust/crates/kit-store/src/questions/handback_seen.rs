//! Did a worker see a run's result, or is it still working (hooks/lib/handback-seen.mjs)? A worker resumed by SendMessage
//! that keeps starting runs and reading them has no unread runs.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use kit_base::file_memo::FileMemo;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, stat_cache, Env};
use serde_json::Value;

use crate::subagent_transcript::{claude_home, is_live, transcript_paths};
use crate::tickets::js_text::date_parse;
use crate::transcript::whole_text;

/// How far an entry's own time may run ahead of its file's.
const CLOCK_SLACK_MS: f64 = 1000.0;

/// `String(value || "")`.
fn text_or_empty(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(other) => other.to_string(),
    }
}

fn after(a: &str, b: &str) -> bool {
    jstext::cmp_utf16(a, b).is_gt()
}

/// True when the roster row says the agent was resumed after its last end and its transcript was written lately.
pub fn resumed_and_live(row: &Value, now_ms: i64, env: &Env) -> bool {
    let resumed = text_or_empty(row.get("resumedAt"));
    let ended = row.get("ts").map_or_else(|| "undefined".to_string(), |ts| ts.as_str().map_or_else(|| ts.to_string(), str::to_string));
    !resumed.is_empty() && after(&resumed, &ended) && is_live(row, now_ms, &claude_home(env))
}

/// Records held at once; a project keeps a few hundred runs.
static RECORDS: FileMemo<Value> = FileMemo::holding(4096);

/// The run's record, read once an event: each run of an agent is weighed against every other one. It is parsed again
/// only when its file changed, since an ended run's record stands.
fn run_record(dir: &str, id: &str, env: &Env) -> Option<Arc<Value>> {
    let path = jspath::join(Style::native(), &[dir, "runs", &format!("{id}.json")]);
    let parsed = || fs::read(&path).ok().and_then(|bytes| serde_json::from_str(&String::from_utf8_lossy(&bytes)).ok()).ok_or(());
    env.once("run-record", &path, |_| env.timed("any.records", || RECORDS.try_get(&path, parsed).ok()))
}

fn started_at(dir: &str, job: &Value, env: &Env) -> String {
    let submitted = text_or_empty(job.get("submittedAt"));
    if !submitted.is_empty() {
        return submitted;
    }
    let id = text_or_empty(job.get("id"));
    text_or_empty(run_record(dir, &id, env).as_ref().and_then(|record| record.get("startedAt")))
}

fn base_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or("")
}

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// True when the line holds `needle` as a whole name, so run `j-1-a` is not read out of `j-1-ab`. A JSON `\n`, `\r` or `\t`
/// before it ends the word ahead.
fn names(line: &str, needle: &str) -> bool {
    line.match_indices(needle).any(|(at, _)| {
        let ahead = &line[..at];
        let starts = match ahead.chars().next_back() {
            Some('n' | 'r' | 't') => ahead[..ahead.len() - 1].ends_with('\\'),
            last => !last.is_some_and(name_char),
        };
        starts && !line[at + needle.len()..].chars().next().is_some_and(name_char)
    })
}

/// The transcript was last written before `since`, so no entry of it is later. An unreadable time says nothing.
fn written_before(path: &str, since: &str) -> bool {
    let written = fs::metadata(path).ok().map(|meta| stat_cache::mtime_ms(&meta));
    written.zip(date_parse(since)).is_some_and(|(written, since)| written + CLOCK_SLACK_MS < since as f64)
}

/// The transcript, the run's finish time and the names searched for.
type Asked = (String, String, String);

/// One search of a transcript: what it answered, for the file of which time and size, and the end of the whole lines it
/// read.
#[derive(Clone)]
struct Searched {
    stat: (f64, u64),
    lines_end: u64,
    /// The bytes before `lines_end`: while they stand, the file was only added to.
    seam: Vec<u8>,
    found: bool,
}

static ANSWERS: LazyLock<Mutex<HashMap<Asked, Searched>>> = LazyLock::new(Mutex::default);
const MOST_ANSWERS: usize = 4096;
const SEAM_BYTES: usize = 64;

fn names_after(text: &str, needles: &[&str], since: &str) -> bool {
    text.split('\n').any(|line| {
        needles.iter().any(|needle| names(line, needle))
            && serde_json::from_str::<Value>(line).is_ok_and(|entry| after(&text_or_empty(entry.get("timestamp")), since))
    })
}

/// The search of `bytes`, which start at `from` in the file.
fn searched(bytes: &[u8], from: u64, stat: (f64, u64), found: bool) -> Searched {
    let whole = bytes.iter().rposition(|&b| b == b'\n').map_or(0, |at| at + 1);
    let seam = bytes[whole.saturating_sub(SEAM_BYTES)..whole].to_vec();
    Searched { stat, lines_end: from + whole as u64, seam, found }
}

/// What the lines added since `held` make of its answer; `None` when the file is not the one searched with more added.
fn extended(path: &str, held: &Searched, stat: (f64, u64), needles: &[&str], since: &str) -> Option<Searched> {
    let from = held.lines_end.checked_sub(held.seam.len() as u64).filter(|_| !held.seam.is_empty() && stat.1 > held.stat.1)?;
    let mut file = fs::File::open(path).ok()?;
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let added = bytes.strip_prefix(held.seam.as_slice())?;
    let found = held.found || names_after(&String::from_utf8_lossy(added), needles, since);
    Some(searched(&bytes, from, stat, found))
}

/// Is a needle named on a line stamped after `since`. The answer holds while the file keeps its time and size, and a file
/// that was added to has only its new lines searched, so an agent's many megabytes are searched once, not at every event.
fn named_after(path: &str, needles: &[&str], since: &str, env: &Env) -> bool {
    let Ok(meta) = fs::metadata(path) else { return false };
    let stat = (stat_cache::mtime_ms(&meta), meta.len());
    let asked = (path.to_string(), since.to_string(), needles.join("\n"));
    let held = ANSWERS.lock().unwrap_or_else(PoisonError::into_inner).get(&asked).cloned();
    if let Some(held) = held.as_ref().filter(|held| held.stat == stat) {
        return held.found;
    }
    let search = || {
        if let Some(more) = held.as_ref().and_then(|held| extended(path, held, stat, needles, since)) {
            return Some(more);
        }
        let text = whole_text(path, env)?;
        let found = names_after(&text, needles, since);
        // A text read earlier in the event may be of a shorter file than the one just measured.
        let known = if text.len() as u64 == stat.1 { stat } else { (stat.0, text.len() as u64) };
        Some(searched(text.as_bytes(), 0, known, found))
    };
    let Some(now) = env.timed("any.search", search) else { return false };
    let found = now.found;
    let mut answers = ANSWERS.lock().unwrap_or_else(PoisonError::into_inner);
    if answers.len() >= MOST_ANSWERS {
        answers.clear();
    }
    answers.insert(asked, now);
    found
}

/// A transcript of an agent that ended before its run did is many megabytes that cannot name the run: it is not opened.
fn transcript_mentions(row: &Value, needles: &[&str], since: &str, env: &Env) -> bool {
    transcript_paths(row, &claude_home(env)).iter().filter(|path| !written_before(path, since)).any(|path| named_after(path, needles, since, env))
}

/// True when the agent started another run after `job` finished, or its transcript names the run id or its output file in an
/// entry written after it finished. `job` is `{ id, fin: { ts } }`; `jobs` is every job of the agent.
pub fn seen_by_agent(dir: &str, row: &Value, job: &Value, jobs: &[Value], env: &Env) -> bool {
    let since = text_or_empty(job.pointer("/fin/ts"));
    let id = job.get("id");
    if jobs.iter().any(|other| other.get("id") != id && after(&started_at(dir, other, env), &since)) {
        return true;
    }
    let id = text_or_empty(id);
    let record = run_record(dir, &id, env);
    let out = text_or_empty(record.as_ref().and_then(|r| r.get("out")));
    let mut needles = vec![id.as_str()];
    if !base_name(&out).is_empty() {
        needles.push(base_name(&out));
    }
    transcript_mentions(row, &needles, &since, env)
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::time::SystemTime;

    use super::*;

    fn entry(run: &str) -> String {
        format!("{{\"timestamp\":\"2026-01-02T00:00:00.000Z\",\"text\":\"{run}\"}}\n")
    }

    /// Writes `text` and gives the file the time `at`.
    fn write_at(path: &std::path::Path, text: &str, at: SystemTime) {
        fs::write(path, text).expect("written");
        File::options().write(true).open(path).and_then(|file| file.set_modified(at)).expect("timed");
    }

    #[test]
    fn a_run_record_written_again_is_read_again() {
        let dir = std::env::temp_dir().join(format!("kit-run-record-{}", std::process::id()));
        fs::create_dir_all(dir.join("runs")).expect("made");
        let (file, at) = (dir.join("runs/j-1.json"), SystemTime::now() - std::time::Duration::from_secs(60));
        let env = Env::from_process();
        let out = || run_record(&dir.to_string_lossy(), "j-1", &env.for_event()).map(|record| record["out"].clone());

        assert_eq!(out(), None);
        write_at(&file, r#"{"out":"a"}"#, at);
        assert_eq!(out(), Some(Value::from("a")));
        write_at(&file, r#"{"out":"bb"}"#, at);
        assert_eq!(out(), Some(Value::from("bb")));
        fs::remove_dir_all(&dir).expect("removed");
    }

    #[test]
    fn a_transcript_of_the_same_time_and_size_is_not_searched_again() {
        let file = std::env::temp_dir().join(format!("kit-handback-seen-{}.jsonl", std::process::id()));
        let path = file.to_string_lossy().into_owned();
        let env = Env::from_process();
        let asked = || named_after(&path, &["run-1"], "2026-01-01T00:00:00.000Z", &env.for_event());
        let at = SystemTime::now();

        write_at(&file, &entry("run-1"), at);
        assert!(asked());
        write_at(&file, &entry("run-2"), at);
        assert!(asked(), "the unchanged file was read again");

        write_at(&file, &format!("{}\n", entry("run-2")), at);
        assert!(!asked(), "a longer file is read");
        write_at(&file, &format!("{}\n", entry("run-1")), at);
        assert!(!asked(), "an answer of none is kept too");

        fs::remove_file(&file).expect("removed");
        assert!(!asked());
    }

    #[test]
    fn a_transcript_added_to_has_only_its_new_lines_searched() {
        let file = std::env::temp_dir().join(format!("kit-handback-added-{}.jsonl", std::process::id()));
        let path = file.to_string_lossy().into_owned();
        let env = Env::from_process();
        let at = SystemTime::now() - std::time::Duration::from_secs(60);
        let first = entry("run-2").repeat(3);

        let asked = || named_after(&path, &["run-1"], "2026-01-01T00:00:00.000Z", &env.for_event());
        write_at(&file, &first, at);
        assert!(!asked());
        // The first line now names the run, ahead of the seam: only a search of the whole file would see it.
        let changed_start = first.replacen("run-2", "run-1", 1);
        write_at(&file, &(changed_start + &entry("run-3")), at);
        assert!(!asked(), "lines already searched were searched again");
        write_at(&file, &(first + &entry("run-3") + &entry("run-1")), at);
        assert!(asked(), "an added line is searched");
        fs::remove_file(&file).expect("removed");
    }
}
