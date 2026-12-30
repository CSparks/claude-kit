//! A session whose process runs no hooks records no write and no call, so only its transcript says that it saved or
//! wrote a file while this call ran.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use hook_core::Call;
use kit_base::iso_time::date_parse;
use kit_base::jspath::{self, Style};
use kit_base::kit_command::second_reading;
use kit_base::paths::git_root;
use kit_shell::shell_cwd::command_cwd;
use kit_shell::shell_segments::shell_of_tool;
use kit_store::subagent_transcript::claude_home;
use kit_store::tool_writes::holds_input;
use serde_json::Value;

use crate::calls::LONGEST_CALL_MS;
use crate::compare::{millis, names, CLOCK_SLACK_MS};
use crate::leads::{kind_of, Kind, Place};

/// A save older than this is no longer looked for; the file is then named.
const TAIL_BYTES: u64 = 512 * 1024;

fn entries(dir: &Path) -> impl Iterator<Item = fs::DirEntry> {
    fs::read_dir(dir).into_iter().flatten().flatten()
}

fn written_since(entry: &fs::DirEntry, since_ms: i64) -> bool {
    let at = entry.metadata().and_then(|found| found.modified()).ok();
    at.is_some_and(|at| millis(at) >= since_ms)
}

/// The transcripts of every other session, its agents' included, that were written since the call began.
fn others(call: &Call, since_ms: i64) -> Vec<PathBuf> {
    let dirs = claude_home(&call.env);
    let session = call.payload.session_id();
    let own = format!("{session}.jsonl");
    let mut found = Vec::new();
    let mut take = |entry: &fs::DirEntry| {
        let path = entry.path();
        if path.extension().is_some_and(|end| end == "jsonl") && written_since(entry, since_ms) {
            found.push(path);
        }
    };
    for home in dirs.homes() {
        for project in entries(&Path::new(home).join("projects")) {
            for entry in entries(&project.path()) {
                let name = entry.file_name();
                if name.to_str().is_some_and(|name| name == session || name == own) {
                    continue;
                }
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    entries(&entry.path().join("subagents")).for_each(|agent| take(&agent));
                } else {
                    take(&entry);
                }
            }
        }
    }
    // `CLAUDE_CONFIG_DIR` can name the home again.
    found.sort();
    found.dedup();
    found
}

fn tail(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(TAIL_BYTES))).ok()?;
    let mut bytes = Vec::new();
    file.take(TAIL_BYTES).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The message blocks of one kind in a row, each with the row.
fn blocks(line: &str, kind: &'static str) -> impl Iterator<Item = (Value, Value)> {
    serde_json::from_str::<Value>(line).ok().into_iter().flat_map(move |row| {
        let found = row.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
        found.into_iter().filter(move |block| block["type"] == kind).map(move |block| (row.clone(), block))
    })
}

/// A file's name as transcripts are searched for it: without its folder, in lower case.
fn base_name(rel: &str) -> String {
    rel.rsplit('/').next().unwrap_or(rel).to_lowercase()
}

/// One tool request of a transcript.
struct Request {
    row: Value,
    block: Value,
    /// Its `file_path` or command in lower case: what it says about a file.
    said: String,
}

/// The requests in the rows that hold one of `names`. Reading a row is the dear part, so each is read once and no other.
fn requests(text: &str, names: &[String]) -> Vec<Request> {
    let holding = text.lines().filter(|line| line.contains("\"tool_use\"")).filter(|line| {
        let folded = line.to_lowercase();
        names.iter().any(|name| folded.contains(name))
    });
    holding
        .flat_map(|line| blocks(line, "tool_use"))
        .map(|(row, block)| {
            let input = &block["input"];
            let said = input["file_path"].as_str().or_else(|| input["command"].as_str()).unwrap_or_default().to_lowercase();
            Request { row, block, said }
        })
        .collect()
}

/// Each result of the tool call `id`, with its row.
fn results<'a>(text: &'a str, id: &'a str) -> impl Iterator<Item = (Value, Value)> + 'a {
    let rows = text.lines().filter(move |line| line.contains(id) && line.contains("\"tool_result\""));
    rows.flat_map(|line| blocks(line, "tool_result")).filter(move |(_, block)| block["tool_use_id"] == id)
}

/// True for a request of `tool` that says what it put in the file: the whole of it, or a text that is in it.
fn accounts(file: &Path, tool: &str, input: &Value) -> bool {
    let said = |field: &str| input[field].as_str().is_some_and(|text| !text.is_empty());
    match tool {
        "Write" => input["content"].is_string() && holds_input(file, input),
        "Edit" => said("new_string") && holds_input(file, input),
        _ => false,
    }
}

fn time_of(row: &Value) -> Option<i64> {
    row["timestamp"].as_str().and_then(|at| date_parse(at, 0))
}

/// True when the tool call `id` did its work after the call began.
fn landed(text: &str, id: &str, since_ms: i64) -> bool {
    results(text, id).any(|(row, block)| block["is_error"] != true && time_of(&row).is_some_and(|at| at >= since_ms))
}

/// True when a shell call of the transcript can have written `rel` at `changed_ms`: it ran then, it may write, it acts in
/// the repo at `root` and its command names the file. A failed command has written too.
fn shell_wrote(text: &str, request: &Request, root: &str, rel: &str, changed_ms: i64, call: &Call) -> bool {
    let tool = request.block["name"].as_str().unwrap_or_default();
    let (command, cwd) = (request.block["input"]["command"].as_str(), request.row["cwd"].as_str());
    let (Some(command), Some(cwd), Some(asked)) = (command, cwd, time_of(&request.row)) else { return false };
    if !matches!(tool, "Bash" | "PowerShell") || changed_ms < asked - CLOCK_SLACK_MS {
        return false;
    }
    let shell = shell_of_tool(tool);
    let dir = command_cwd(command, cwd, None, shell, &call.env);
    let home = call.env.home_dir();
    let place = Place { dir: &dir, kit_root: &call.kit_root, home: &home };
    let may_write = |command: &str| kind_of(command, shell == "powershell", place).0 > Kind::Builder;
    let writes = may_write(command) || second_reading(command).is_some_and(|reading| may_write(&reading.text));
    if !names(command, &jspath::slashed(&dir), rel) || !writes {
        return false;
    }
    let id = request.block["id"].as_str().unwrap_or_default();
    let answered = results(text, id).find_map(|(row, _)| time_of(&row));
    changed_ms <= answered.unwrap_or(asked + LONGEST_CALL_MS) + CLOCK_SLACK_MS && git_root(&dir, &call.env) == root
}

/// True when an Edit or Write of the transcript accounts for the file as it stands.
fn saved(text: &str, request: &Request, file: &Path, since_ms: i64) -> bool {
    let input = &request.block["input"];
    // Following a path's links asks the disk, so only for an Edit or Write, which `accounts` knows by its fields.
    let Some(path) = input["file_path"].as_str() else { return false };
    let target = jspath::realpath(path);
    target.is_some_and(|target| file.to_str().and_then(jspath::realpath).is_some_and(|file| file == target))
        && accounts(file, request.block["name"].as_str().unwrap_or_default(), input)
        && request.block["id"].as_str().is_some_and(|id| landed(text, id, since_ms))
}

/// Takes out of `files` (paths below `root`) each one that another session saved with Edit or Write since the call
/// began, and each one this command does not name that another session's shell command named while it changed.
pub fn drop_saved_elsewhere(root: &str, files: &mut Vec<String>, since_ms: i64, call: &Call) {
    if files.is_empty() {
        return;
    }
    let since = since_ms - CLOCK_SLACK_MS;
    let dir = jspath::resolve(Style::native(), call.work_dir(), &[]);
    let dir = jspath::slashed(&dir);
    for transcript in others(call, since) {
        let Some(text) = tail(&transcript) else { continue };
        let asked = requests(&text, &files.iter().map(|rel| base_name(rel)).collect::<Vec<_>>());
        files.retain(|rel| {
            let name = base_name(rel);
            // A request that does not name the file says nothing about it.
            let mut about = asked.iter().filter(|request| request.said.contains(&name)).peekable();
            if about.peek().is_none() {
                return true;
            }
            let file = Path::new(root).join(rel);
            let changed = fs::metadata(&file).and_then(|found| found.modified()).ok().map(millis);
            let by_shell = if names(call.payload.command(), &dir, rel) { None } else { changed };
            !about.any(|request| {
                saved(&text, request, &file, since) || by_shell.is_some_and(|at| shell_wrote(&text, request, root, rel, at, call))
            })
        });
        if files.is_empty() {
            return;
        }
    }
}
