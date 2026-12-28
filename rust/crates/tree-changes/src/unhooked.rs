//! A session whose process runs no hooks records no write and no call, so only its transcript says that it saved or
//! wrote a file while this call ran.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use hook_core::Call;
use kit_base::iso_time::date_parse;
use kit_base::jspath::{self, Style};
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

/// The message blocks of one kind in the rows that hold `needle`, each with its row.
fn blocks<'a>(text: &'a str, needle: &'a str, kind: &'static str) -> impl Iterator<Item = (Value, Value)> + 'a {
    let quoted = format!("\"{kind}\"");
    text.lines().filter(move |line| line.contains(needle) && line.contains(&quoted)).filter_map(|line| serde_json::from_str::<Value>(line).ok()).flat_map(move |row| {
        let found = row.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
        found.into_iter().filter(move |block| block["type"] == kind).map(move |block| (row.clone(), block))
    })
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
    blocks(text, id, "tool_result").any(|(row, block)| {
        block["tool_use_id"] == id && block["is_error"] != true && time_of(&row).is_some_and(|at| at >= since_ms)
    })
}

/// True when a shell call of the transcript can have written `rel` at `changed_ms`: it ran then, it may write, it acts in
/// the repo at `root` and its command names the file. A failed command has written too.
fn shell_wrote(text: &str, root: &str, rel: &str, changed_ms: i64, call: &Call) -> bool {
    let home = call.env.home_dir();
    // Only the rows that hold the file's name are read as JSON.
    let name = rel.rsplit('/').next().unwrap_or(rel);
    blocks(text, name, "tool_use").any(|(row, block)| {
        let tool = block["name"].as_str().unwrap_or_default();
        let (Some(command), Some(cwd), Some(asked)) = (block["input"]["command"].as_str(), row["cwd"].as_str(), time_of(&row)) else { return false };
        if !matches!(tool, "Bash" | "PowerShell") || changed_ms < asked - CLOCK_SLACK_MS {
            return false;
        }
        let shell = shell_of_tool(tool);
        let dir = command_cwd(command, cwd, None, shell, &call.env);
        let place = Place { dir: &dir, kit_root: &call.kit_root, home: &home };
        if !names(command, &jspath::slashed(&dir), rel) || kind_of(command, shell == "powershell", place).0 <= Kind::Builder {
            return false;
        }
        let id = block["id"].as_str().unwrap_or_default();
        let answered = blocks(text, id, "tool_result").filter(|(_, result)| result["tool_use_id"] == id).find_map(|(row, _)| time_of(&row));
        changed_ms <= answered.unwrap_or(asked + LONGEST_CALL_MS) + CLOCK_SLACK_MS && git_root(&dir, &call.env) == root
    })
}

/// True when an Edit or Write of the transcript accounts for the file as it stands.
fn saved(text: &str, file: &Path, since_ms: i64) -> bool {
    blocks(text, "\"tool_use\"", "tool_use").any(|(_, block)| {
        let input = &block["input"];
        let target = input["file_path"].as_str().and_then(|path| fs::canonicalize(path).ok());
        target.is_some_and(|target| fs::canonicalize(file).is_ok_and(|file| file == target))
            && accounts(file, block["name"].as_str().unwrap_or_default(), input)
            && block["id"].as_str().is_some_and(|id| landed(text, id, since_ms))
    })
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
        let folded = text.to_lowercase();
        files.retain(|rel| {
            // A transcript that never names the file says nothing about it.
            if !folded.contains(&rel.rsplit('/').next().unwrap_or(rel).to_lowercase()) {
                return true;
            }
            let file = Path::new(root).join(rel);
            let changed = fs::metadata(&file).and_then(|found| found.modified()).ok().map(millis);
            let theirs = !names(call.payload.command(), &dir, rel) && changed.is_some_and(|at| shell_wrote(&text, root, rel, at, call));
            !theirs && !saved(&text, &file, since)
        });
        if files.is_empty() {
            return;
        }
    }
}
