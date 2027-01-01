//! Keeps only the never-exited shells that can still be alive (hooks/orphan-verify.mjs). A task output file with no end
//! marker is a candidate: the row is dropped when the transcripts or the process list show it ended. What a shell came to
//! is remembered while its output stays the same, and a transcript is read on from where the last look stopped, so a Stop
//! beside an old shell costs a few file checks.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::fs::{File, Metadata};
use std::hash::{Hash, Hasher};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use kit_base::jspath::{self, Style};
use kit_base::stat_cache::mtime_ms;
use kit_base::{jsjson, jstext, Env};
use kit_broker::lock::pid_alive;
use kit_broker::slots::iso_time::date_parse;
use kit_store::questions::orphan_shells::{exited, orphan_shells, transcript_base, Orphan, OrphanQuery, ShellCommands, ORPHAN_AGE_MIN};
use regex::Regex;
use serde_json::Value;

const UNKNOWN_COMMAND: &str = "(command unknown)";
const UNVERIFIED_SILENT_MS: f64 = 2.0 * 60.0 * 60.0 * 1000.0;
const SIGNATURE_TOKENS: usize = 3;
const MIN_TOKEN_UNITS: usize = 8;
const CALL_SLACK_MS: f64 = 60_000.0;
const FOREGROUND_READ_MAX_BYTES: u64 = 4 << 20;
/// A live shell is looked up among the processes again after this, as the system gives an old pid to a new process.
const RECHECK_MS: i64 = 10 * MS_PER_MIN;
const MS_PER_MIN: i64 = 60 * 1000;
/// Bytes kept from before the place a file was read to. They show that it is still the same file, and hold the start of a
/// notification that ends in what is added.
const MARK_BYTES: usize = 1024;
const MOST_KEPT: usize = 512;

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a fixed pattern")
}

static NOTIFICATION: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?s)<task-id>([a-z0-9]+)</task-id>.{0,600}?<status>(?:completed|failed|killed|stopped)</status>"));
static AGENT_OUTPUT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^a[a-z0-9]{8,}\.output$"));
static MOVED: LazyLock<Regex> = LazyLock::new(|| pattern("moved to the background|running in background with ID"));

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OsProcess {
    pub pid: u32,
    pub ppid: u32,
    pub cmd: String,
}

/// A Bash call a transcript shows returning in the foreground.
#[derive(Clone, Debug, PartialEq)]
pub struct Returned {
    pub started_at: f64,
    pub ended_at: f64,
    /// Hashes of its standard output, and of that with standard error.
    pub outputs: [u64; 2],
}

pub struct Verify<'a> {
    pub project: &'a str,
    /// Called at most once, and only when a row needs it.
    pub processes: &'a dyn Fn() -> Option<Vec<OsProcess>>,
    pub now_ms: i64,
    /// The asking process, never a match.
    pub self_pid: u32,
    pub env: &'a Env,
}

fn hash_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// How far a growing file of lines was read.
#[derive(Clone, Debug, Default)]
pub struct Tail {
    pub offset: u64,
    mark: Vec<u8>,
}

impl Tail {
    /// The whole lines added since the last call. A file that is another than it was, shorter or rewritten, is read from its
    /// start. A last line with no newline counts once it reads as JSON.
    pub fn read(&mut self, path: &str) -> io::Result<Added> {
        let mut file = File::open(path)?;
        let mut mark = vec![0; self.mark.len()];
        let same = file.metadata()?.len() >= self.offset
            && file.seek(SeekFrom::Start(self.offset - mark.len() as u64)).and_then(|_| file.read_exact(&mut mark)).is_ok()
            && mark == self.mark;
        if !same {
            *self = Tail::default();
            file.seek(SeekFrom::Start(0))?;
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let whole = bytes.iter().rposition(|&b| b == b'\n').map_or(0, |last| last + 1);
        if jsjson::parse(&String::from_utf8_lossy(&bytes[whole..])).is_err() {
            bytes.truncate(whole);
        }
        let added = Added { from: self.offset, started_over: !same, before: std::mem::take(&mut self.mark), bytes };
        self.offset += added.bytes.len() as u64;
        // Cut before it is copied: the mark of a transcript of hundreds of megabytes is kept for the life of the service.
        let last = &added.bytes[added.bytes.len().saturating_sub(MARK_BYTES)..];
        let joined = [added.before.as_slice(), last].concat();
        self.mark = joined[joined.len().saturating_sub(MARK_BYTES)..].to_vec();
        Ok(added)
    }
}

#[cfg(test)]
mod tail_tests {
    use super::*;

    #[test]
    fn a_mark_holds_no_more_than_its_bytes_and_a_grown_file_goes_on_from_it() {
        let file = std::env::temp_dir().join(format!("kit-tail-{}.jsonl", std::process::id()));
        let path = file.to_string_lossy();
        let mut tail = Tail::default();
        let (mut text, mut read) = (String::new(), Vec::new());
        for line in ["{}\n".repeat(MARK_BYTES * 100), "{}\n".to_string(), "[1]\n".to_string()] {
            text += &line;
            std::fs::write(&file, &text).unwrap();
            let added = tail.read(&path).unwrap();
            assert_eq!((added.from, added.started_over), (read.len() as u64, false));
            read.extend(added.bytes);
            assert!(tail.mark.capacity() <= MARK_BYTES && text.as_bytes().ends_with(&tail.mark));
        }
        assert_eq!(read, text.as_bytes());
        std::fs::remove_file(&file).unwrap();
    }
}

pub struct Added {
    /// Where `bytes` begin in the file.
    pub from: u64,
    /// What was taken from the file before no longer holds.
    pub started_over: bool,
    /// The bytes just before.
    before: Vec<u8>,
    pub bytes: Vec<u8>,
}

/// What a transcript says of its shell calls.
#[derive(Default)]
struct Calls {
    read: Tail,
    /// Task ids the harness reported completed, failed, killed or stopped.
    finished: HashSet<String>,
    shells: ShellCommands,
    /// The foreground calls whose result is still to come, with their start.
    running: HashMap<String, f64>,
    returned: Vec<Returned>,
}

impl Calls {
    fn of(path: &str) -> Calls {
        let mut calls = Calls::default();
        calls.read_on(path);
        calls
    }

    /// A file that cannot be read says nothing.
    fn read_on(&mut self, path: &str) {
        let Ok(added) = self.read.read(path) else { return };
        if added.started_over {
            *self = Calls { read: std::mem::take(&mut self.read), ..Calls::default() };
        }
        if added.bytes.is_empty() {
            return;
        }
        let text = [added.before, added.bytes].concat();
        self.finished.extend(NOTIFICATION.captures_iter(&String::from_utf8_lossy(&text)).map(|found| found[1].to_string()));
        let new = &text[text.len() - (self.read.offset - added.from) as usize..];
        for line in String::from_utf8_lossy(new).split('\n').filter(|line| line.contains("\"tool_use")) {
            if let Ok(entry) = jsjson::parse(line) {
                self.shells.push(&entry);
                self.push_foreground(&entry);
            }
        }
    }

    /// A call moved to the background is never among those that returned.
    fn push_foreground(&mut self, entry: &Value) {
        let text = |block: &Value, key: &str| block.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        for block in entry.pointer("/message/content").and_then(Value::as_array).into_iter().flatten() {
            let background = block.pointer("/input/run_in_background").and_then(Value::as_bool).unwrap_or(false);
            if text(block, "type") == "tool_use" && text(block, "name") == "Bash" && !background {
                self.running.insert(text(block, "id"), when(entry));
            }
            if text(block, "type") != "tool_result" {
                continue;
            }
            let Some(started_at) = self.running.remove(&text(block, "tool_use_id")) else { continue };
            let Some(result) = entry.get("toolUseResult") else { continue };
            let Some(stdout) = result.get("stdout").and_then(Value::as_str) else { continue };
            let moved_id = result.get("backgroundTaskId").is_some_and(|id| !id.is_null() && id != "");
            if moved_id || block.get("content").is_some_and(|c| MOVED.is_match(&jstext::to_json(c))) {
                continue;
            }
            let stdout = jstext::trim(stdout);
            let both = format!("{stdout}\n{}", jstext::trim(result.get("stderr").and_then(Value::as_str).unwrap_or("")));
            self.returned.push(Returned { started_at, ended_at: when(entry), outputs: [hash_of(stdout), hash_of(jstext::trim(&both))] });
        }
    }
}

/// Task ids the harness reported completed, failed, killed or stopped.
pub fn finished_tasks(transcript_path: &str) -> HashSet<String> {
    Calls::of(transcript_path).finished
}

/// Every Bash call a transcript shows returning in the foreground.
pub fn foreground_returns(transcript_path: &str) -> Vec<Returned> {
    Calls::of(transcript_path).returned
}

/// The machine's processes, `None` when they cannot be read. It starts no program.
pub fn os_processes(_cwd: &str, _env: &Env) -> Option<Vec<OsProcess>> {
    let table = crate::machine::table().ok()?;
    Some(table.into_iter().map(|p| OsProcess { pid: p.pid, ppid: p.ppid, cmd: p.command }).collect())
}

/// The longest few tokens of a command: quoting differs between the call and the process command line, words do not.
fn signature(command: &str) -> Vec<&str> {
    let mut tokens: Vec<&str> = Vec::new();
    for token in command.split(|c: char| jstext::is_space(c) || "\"'`|&;<>()".contains(c)) {
        if token.encode_utf16().count() >= MIN_TOKEN_UNITS && !tokens.contains(&token) {
            tokens.push(token);
        }
    }
    tokens.sort_by_key(|t| std::cmp::Reverse(t.encode_utf16().count()));
    tokens.truncate(SIGNATURE_TOKENS);
    tokens
}

/// The session transcript and the subagent transcripts its tasks folder holds.
fn transcripts_of(transcript: &str, tasks_dir: &str) -> Vec<String> {
    let mut found = vec![transcript.to_string()];
    let Ok(entries) = std::fs::read_dir(tasks_dir) else { return found };
    let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| AGENT_OUTPUT.is_match(n)).collect();
    names.sort();
    found.extend(names.iter().map(|name| jspath::join(Style::native(), &[tasks_dir, name])));
    found
}

fn when(entry: &Value) -> f64 {
    entry.get("timestamp").and_then(Value::as_str).and_then(date_parse).map_or(f64::NAN, |ms| ms as f64)
}

/// The file holds exactly what a returned foreground call printed, begun with that call and not written after it.
fn returned_in_foreground(file: &str, transcripts: &[Calls]) -> bool {
    let Ok(stat) = std::fs::metadata(file) else { return false };
    if stat.len() == 0 || stat.len() > FOREGROUND_READ_MAX_BYTES {
        return false;
    }
    let Ok(content) = std::fs::read(file) else { return false };
    let content = String::from_utf8_lossy(&content);
    let text = jstext::trim(&content);
    let written = mtime_ms(&stat);
    let born = stat.created().ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
    let started = if born > 0.0 { born.min(written) } else { written };
    let printed = hash_of(text);
    !text.is_empty()
        && transcripts.iter().flat_map(|calls| &calls.returned).any(|r| {
            r.outputs.contains(&printed) && started >= r.started_at - CALL_SLACK_MS && started <= r.ended_at && written <= r.ended_at + CALL_SLACK_MS
        })
}

fn is_silent(row: &Orphan, now_ms: i64) -> bool {
    std::fs::metadata(&row.file).is_ok_and(|meta| now_ms as f64 - mtime_ms(&meta) >= UNVERIFIED_SILENT_MS)
}

/// A row nothing can check stays listed while its output is recent.
fn keep_unverified(kept: &mut Vec<Orphan>, row: Orphan, command: String, now_ms: i64) {
    if !is_silent(&row, now_ms) {
        kept.push(Orphan { command, unverified: true, ..row });
    }
}

type Stamp = (u64, u64);

/// What an output file's shell came to.
#[derive(Clone)]
enum Known {
    /// Ended, as long as the file stays as it was.
    Ended(Stamp),
    /// Ran as this process, at this time.
    Live { process: OsProcess, command: String, at_ms: i64 },
    /// Its command is unknown or too short to look for.
    Unchecked { command: String },
}

/// What outlives an event belongs to a file, never to a session.
#[derive(Default)]
struct Memory {
    shells: HashMap<String, Known>,
    transcripts: HashMap<String, Calls>,
    /// The rows the last look at a session kept, with its time.
    listed: HashMap<String, (i64, Vec<Orphan>)>,
}

fn memory() -> MutexGuard<'static, Memory> {
    static KEPT: LazyLock<Mutex<Memory>> = LazyLock::new(Mutex::default);
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn put<T>(into: &mut HashMap<String, T>, file: &str, value: T) {
    if into.len() >= MOST_KEPT {
        into.clear();
    }
    into.insert(file.to_string(), value);
}

fn stamp(meta: &Metadata) -> Stamp {
    (mtime_ms(meta).to_bits(), meta.len())
}

fn remember_ended(file: &str) {
    if let Ok(meta) = std::fs::metadata(file) {
        put(&mut memory().shells, file, Known::Ended(stamp(&meta)));
    }
}

/// The rows an earlier look showed to be still there, and those a new look has to settle: `unverified` ones the last look
/// could not check. Reads no transcript and no process list.
fn settled(list: Vec<Orphan>, now_ms: i64) -> (Vec<Orphan>, Vec<Orphan>) {
    let (mut kept, mut open) = (Vec::new(), Vec::new());
    for row in list {
        let known = memory().shells.get(&row.file).cloned();
        match known {
            Some(Known::Unchecked { command }) if !is_silent(&row, now_ms) => open.push(Orphan { command, unverified: true, ..row }),
            Some(Known::Ended(then)) if std::fs::metadata(&row.file).is_ok_and(|meta| stamp(&meta) == then) => {}
            Some(Known::Live { process, command, at_ms }) if now_ms - at_ms < RECHECK_MS && pid_alive(i64::from(process.pid)) => kept.push(alive(row, command, &process)),
            _ => open.push(row),
        }
    }
    (kept, open)
}

static LOOKING: AtomicBool = AtomicBool::new(false);

struct Look;

impl Drop for Look {
    fn drop(&mut self) {
        LOOKING.store(false, Ordering::Release);
    }
}

fn whose(project: &str, session: &str) -> String {
    format!("{project}/{session}")
}

/// The never-exited shells of a session that its last look found, as they are now; empty before the first. Reads the
/// files of those shells alone.
pub fn listed(project: &str, session: &str, now_ms: i64) -> Vec<Orphan> {
    let Some((at_ms, found)) = memory().listed.get(&whose(project, session)).cloned() else { return Vec::new() };
    let since_min = (now_ms - at_ms).max(0) / MS_PER_MIN;
    let running = found.into_iter().filter(|row| !exited(&row.file).unwrap_or(true));
    let aged = running.map(|row| Orphan { age_min: row.age_min + since_min, unverified: false, ..row }).collect();
    let (mut rows, open) = settled(aged, now_ms);
    rows.extend(open.into_iter().filter(|row| row.unverified));
    rows
}

/// Lists the shells of a session that `skip` does not name and settles each, on a thread of its own, one look at a time.
/// [`listed`] has the outcome afterwards.
pub fn look_for(project: &str, session: &str, now_ms: i64, env: &Env, skip: impl Fn(&str) -> bool + Send + 'static) {
    if LOOKING.swap(true, Ordering::AcqRel) {
        return;
    }
    let look = Look;
    let (project, session, env) = (project.to_string(), session.to_string(), env.counted_apart());
    // A thread that cannot start drops `look`, so the next stop tries again.
    let _ = std::thread::Builder::new().name("orphan-look".into()).spawn(move || {
        let _look = look;
        let query = OrphanQuery { project: &project, session: Some(&session), ids: None, min_age_min: ORPHAN_AGE_MIN, commands: &HashMap::new(), now_ms, skip: &skip };
        let processes = || os_processes("", &env);
        let verify = Verify { project: &project, processes: &processes, now_ms, self_pid: std::process::id(), env: &env };
        let found = verify_orphans(orphan_shells(&query, &env), &verify);
        put(&mut memory().listed, &whose(&project, &session), (now_ms, found));
    });
}

/// True while a look is under way.
pub fn looking() -> bool {
    LOOKING.load(Ordering::Acquire)
}

fn alive(row: Orphan, command: String, process: &OsProcess) -> Orphan {
    Orphan { command, pid: Some(process.pid), ppid: Some(process.ppid), cmdline: process.cmd.clone(), unverified: false, ..row }
}

pub fn verify_orphans(list: Vec<Orphan>, verify: &Verify) -> Vec<Orphan> {
    let (mut kept, open) = settled(list, verify.now_ms);
    let mut by_session: Vec<(String, Vec<Orphan>)> = Vec::new();
    for row in open {
        match by_session.iter_mut().find(|(session, _)| *session == row.session) {
            Some((_, rows)) => rows.push(row),
            None => by_session.push((row.session.clone(), vec![row])),
        }
    }
    let mut processes: Option<Option<Vec<OsProcess>>> = None;
    let base = transcript_base(verify.env);
    for (session, rows) in by_session {
        let transcript = jspath::join(Style::native(), &[&base, verify.project, &format!("{session}.jsonl")]);
        let files = transcripts_of(&transcript, &rows[0].tasks_dir);
        // Read without the lock; a look at the same time reads them from the start.
        let mut transcripts: Vec<Calls> = files.iter().map(|file| memory().transcripts.remove(file).unwrap_or_default()).collect();
        for (calls, file) in transcripts.iter_mut().zip(&files) {
            calls.read_on(file);
        }
        for row in rows {
            if transcripts[0].finished.contains(&row.id) || returned_in_foreground(&row.file, &transcripts) {
                remember_ended(&row.file);
                continue;
            }
            let command = match transcripts.iter().find_map(|calls| calls.shells.by_task.get(&row.id)).filter(|c| !c.is_empty()) {
                Some(found) if row.command == UNKNOWN_COMMAND => found.clone(),
                _ => row.command.clone(),
            };
            let tokens = if command == UNKNOWN_COMMAND { Vec::new() } else { signature(&command) };
            if tokens.is_empty() {
                put(&mut memory().shells, &row.file, Known::Unchecked { command: command.clone() });
                keep_unverified(&mut kept, row, command, verify.now_ms);
                continue;
            }
            let Some(running) = processes.get_or_insert_with(|| (verify.processes)()) else {
                keep_unverified(&mut kept, row, command, verify.now_ms);
                continue;
            };
            match running.iter().find(|p| p.pid != verify.self_pid && tokens.iter().all(|t| p.cmd.contains(t))) {
                Some(process) => {
                    put(&mut memory().shells, &row.file, Known::Live { process: process.clone(), command: command.clone(), at_ms: verify.now_ms });
                    kept.push(alive(row, command, process));
                }
                None => remember_ended(&row.file),
            }
        }
        for (calls, file) in transcripts.into_iter().zip(&files) {
            put(&mut memory().transcripts, file, calls);
        }
    }
    kept.sort_by_key(|row| std::cmp::Reverse(row.age_min));
    kept
}
