//! Keeps only the never-exited shells that can still be alive (hooks/orphan-verify.mjs). A task output file with no end
//! marker is a candidate: the row is dropped when the transcripts or the process list show it ended.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::{jsjson, jstext, Env};
use kit_broker::slots::iso_time::date_parse;
use kit_store::questions::orphan_shells::{shell_commands, transcript_base, Orphan};
use regex::Regex;
use serde_json::Value;

use crate::process_tree::output_of;
use crate::JS_SPACE;

const UNKNOWN_COMMAND: &str = "(command unknown)";
const UNVERIFIED_SILENT_MS: f64 = 2.0 * 60.0 * 60.0 * 1000.0;
const LIST_LIMIT_MS: u64 = 15_000;
const SIGNATURE_TOKENS: usize = 3;
const MIN_TOKEN_UNITS: usize = 8;
const CALL_SLACK_MS: f64 = 60_000.0;
const FOREGROUND_READ_MAX_BYTES: u64 = 4 << 20;
const PS_LIST: &str = "Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,CommandLine | ConvertTo-Json -Compress";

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
    /// Its standard output, and that with standard error.
    pub outputs: [String; 2],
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

fn read(path: &str) -> Option<String> {
    std::fs::read(path).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Task ids the harness reported completed, failed, killed or stopped.
pub fn finished_tasks(transcript_path: &str) -> HashSet<String> {
    let content = read(transcript_path).unwrap_or_default();
    NOTIFICATION.captures_iter(&content).map(|found| found[1].to_string()).collect()
}

fn windows_processes(out: &str) -> Option<Vec<OsProcess>> {
    let parsed: Value = serde_json::from_str(jstext::trim(out)).ok()?;
    let rows = match parsed {
        Value::Array(rows) => rows,
        one => vec![one],
    };
    let id = |row: &Value, key: &str| row.get(key).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
    Some(
        rows.iter()
            .map(|r| OsProcess { pid: id(r, "ProcessId"), ppid: id(r, "ParentProcessId"), cmd: r.get("CommandLine").and_then(Value::as_str).unwrap_or("").to_string() })
            .collect(),
    )
}

fn posix_processes(out: &str) -> Vec<OsProcess> {
    static ROW: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"^[{JS_SPACE}]*([0-9]+)[{JS_SPACE}]+([0-9]+)[{JS_SPACE}]+([^\r]*)$")));
    out.split('\n')
        .filter_map(|line| ROW.captures(line))
        .map(|row| OsProcess { pid: row[1].parse().unwrap_or(0), ppid: row[2].parse().unwrap_or(0), cmd: row[3].to_string() })
        .collect()
}

/// The machine's processes, `None` when they cannot be read. Starts one program.
pub fn os_processes(cwd: &str, env: &Env) -> Option<Vec<OsProcess>> {
    let ran = if env.is_windows() {
        output_of("powershell", &["-NoProfile", "-Command", PS_LIST], cwd, env, Some(LIST_LIMIT_MS))
    } else {
        output_of("ps", &["-eo", "pid=,ppid=,args="], cwd, env, Some(LIST_LIMIT_MS))
    };
    let out = ran.ok()?;
    if env.is_windows() { windows_processes(&out) } else { Some(posix_processes(&out)) }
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

fn commands_of(transcripts: &[String]) -> HashMap<String, String> {
    let mut commands = HashMap::new();
    for file in transcripts {
        for (id, command) in shell_commands(file) {
            commands.entry(id).or_insert(command);
        }
    }
    commands
}

fn when(entry: &Value) -> f64 {
    entry.get("timestamp").and_then(Value::as_str).and_then(date_parse).map_or(f64::NAN, |ms| ms as f64)
}

/// Every Bash call a transcript shows returning in the foreground; one moved to the background is never among them.
pub fn foreground_returns(transcript_path: &str) -> Vec<Returned> {
    let mut starts: HashMap<String, f64> = HashMap::new();
    let mut returned = Vec::new();
    let content = read(transcript_path).unwrap_or_default();
    for line in content.split('\n').filter(|line| line.contains("\"tool_use")) {
        let Ok(entry) = jsjson::parse(line) else { continue };
        let text = |block: &Value, key: &str| block.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        for block in entry.pointer("/message/content").and_then(Value::as_array).into_iter().flatten() {
            let background = block.pointer("/input/run_in_background").and_then(Value::as_bool).unwrap_or(false);
            if text(block, "type") == "tool_use" && text(block, "name") == "Bash" && !background {
                starts.insert(text(block, "id"), when(&entry));
            }
            let Some(result) = entry.get("toolUseResult") else { continue };
            let Some(&started_at) = starts.get(&text(block, "tool_use_id")) else { continue };
            let Some(stdout) = result.get("stdout").and_then(Value::as_str) else { continue };
            let moved_id = result.get("backgroundTaskId").is_some_and(|id| !id.is_null() && id != "");
            if text(block, "type") != "tool_result" || moved_id || block.get("content").is_some_and(|c| MOVED.is_match(&jstext::to_json(c))) {
                continue;
            }
            let stdout = jstext::trim(stdout).to_string();
            let both = format!("{stdout}\n{}", jstext::trim(result.get("stderr").and_then(Value::as_str).unwrap_or("")));
            returned.push(Returned { started_at, ended_at: when(&entry), outputs: [stdout, jstext::trim(&both).to_string()] });
        }
    }
    returned
}

/// The file holds exactly what a returned foreground call printed, begun with that call and not written after it.
fn returned_in_foreground(file: &str, returns: &[Returned]) -> bool {
    let Ok(stat) = std::fs::metadata(file) else { return false };
    if stat.len() == 0 || stat.len() > FOREGROUND_READ_MAX_BYTES {
        return false;
    }
    let Some(content) = read(file) else { return false };
    let text = jstext::trim(&content);
    let written = kit_base::stat_cache::mtime_ms(&stat);
    let born = stat.created().ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
    let started = if born > 0.0 { born.min(written) } else { written };
    !text.is_empty()
        && returns.iter().any(|r| {
            r.outputs.iter().any(|o| o == text) && started >= r.started_at - CALL_SLACK_MS && started <= r.ended_at && written <= r.ended_at + CALL_SLACK_MS
        })
}

/// A row nothing can check stays listed while its output is recent.
fn keep_unverified(kept: &mut Vec<Orphan>, row: Orphan, command: String, now_ms: i64) {
    let silent = std::fs::metadata(&row.file).ok().map_or(0.0, |m| now_ms as f64 - kit_base::stat_cache::mtime_ms(&m));
    if silent < UNVERIFIED_SILENT_MS {
        kept.push(Orphan { command, unverified: true, ..row });
    }
}

pub fn verify_orphans(list: Vec<Orphan>, verify: &Verify) -> Vec<Orphan> {
    let mut by_session: Vec<(String, Vec<Orphan>)> = Vec::new();
    for row in list {
        match by_session.iter_mut().find(|(session, _)| *session == row.session) {
            Some((_, rows)) => rows.push(row),
            None => by_session.push((row.session.clone(), vec![row])),
        }
    }
    let mut kept = Vec::new();
    let mut processes: Option<Option<Vec<OsProcess>>> = None;
    let base = transcript_base(verify.env);
    for (session, rows) in by_session {
        let transcript = jspath::join(Style::native(), &[&base, verify.project, &format!("{session}.jsonl")]);
        let finished = finished_tasks(&transcript);
        let transcripts = transcripts_of(&transcript, &rows[0].tasks_dir);
        let commands = commands_of(&transcripts);
        let mut returns: Option<Vec<Returned>> = None;
        for row in rows {
            if finished.contains(&row.id) {
                continue;
            }
            if returned_in_foreground(&row.file, returns.get_or_insert_with(|| transcripts.iter().flat_map(|t| foreground_returns(t)).collect())) {
                continue;
            }
            let command = match commands.get(&row.id).filter(|c| !c.is_empty()) {
                Some(found) if row.command == UNKNOWN_COMMAND => found.clone(),
                _ => row.command.clone(),
            };
            let tokens = if command == UNKNOWN_COMMAND { Vec::new() } else { signature(&command) };
            if tokens.is_empty() {
                keep_unverified(&mut kept, row, command, verify.now_ms);
                continue;
            }
            let Some(running) = processes.get_or_insert_with(|| (verify.processes)()) else {
                keep_unverified(&mut kept, row, command, verify.now_ms);
                continue;
            };
            let live = running.iter().find(|p| p.pid != verify.self_pid && tokens.iter().all(|t| p.cmd.contains(t)));
            if let Some(live) = live {
                let row = Orphan { pid: Some(live.pid), ppid: Some(live.ppid), cmdline: live.cmd.clone(), ..row };
                kept.push(Orphan { command, ..row });
            }
        }
    }
    kept.sort_by_key(|row| std::cmp::Reverse(row.age_min));
    kept
}
