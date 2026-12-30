//! The hook's record of one plain `claims --done <file> ...` call (hooks/lib/claims-stamp.mjs, KIT-T2567): the call runs
//! as it was written, and `scripts/claims.mjs` reads here who sent it. The record is a file beside the release stamps,
//! naming the caller and the files; it is spent once and lapses with them.

use std::fs;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::private_dir::write_exclusive;
use kit_base::{jstext, Env};
use regex::Regex;
use serde_json::{json, Value};

use crate::stamp::{is_fresh, new_nonce, stamp_dir, sweep};

const PREFIX: &str = "done-";

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

/// A file word the shell passes on as written: bare characters it gives no meaning, or one quoted span with nothing to
/// expand. A bare backslash is an escape in bash and a separator in PowerShell.
const BASH_WORD: &str = r#"(?:[A-Za-z0-9_./:@+,=-]+|"[^"$`\r\n]+"|'[^'\r\n]+')"#;
const POWERSHELL_WORD: &str = r#"(?:[A-Za-z0-9_./\\:@+,=-]+|"[^"$`\r\n]+"|'[^'\r\n]+')"#;

static BASH_LINE: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"^claims[ \t]+--done((?:[ \t]+{BASH_WORD})+)$")));
static POWERSHELL_LINE: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"^claims[ \t]+--done((?:[ \t]+{POWERSHELL_WORD})+)$")));
static WORD: LazyLock<Regex> = LazyLock::new(|| pattern(POWERSHELL_WORD));
static DRIVE_PATH: LazyLock<Regex> = LazyLock::new(|| pattern(r"^/([A-Za-z])(/|$)"));

/// The files of a command that is one plain `claims --done <file> ...` and nothing else.
pub fn plain_done(command: &str, tool: &str) -> Option<Vec<String>> {
    let line = if tool == "PowerShell" { &POWERSHELL_LINE } else { &BASH_LINE };
    let words = line.captures(command.trim())?.get(1)?.as_str();
    let files: Vec<String> = WORD.find_iter(words).map(|word| word.as_str().trim_matches(['"', '\'']).to_string()).collect();
    files.iter().all(|file| !file.starts_with('-')).then_some(files)
}

/// The one spelling of a path both sides compare: absolute, forward slashes, no case on Windows.
fn key(cwd: &str, file: &str) -> String {
    // Git Bash hands a program `D:/x` for `/d/x`.
    let file = if cfg!(windows) { DRIVE_PATH.replace(file, "$1:/").into_owned() } else { file.to_string() };
    let path = jspath::resolve(Style::native(), cwd, &[&file]).replace('\\', "/");
    if cfg!(windows) { path.to_lowercase() } else { path }
}

/// Who sent a call.
pub struct Caller<'a> {
    pub session: &'a str,
    pub agent: &'a str,
    pub call: &'a str,
}

/// Notes that `caller` asked to let go of `files`. An error leaves no record, so the script releases nothing.
pub fn record(files: &[String], cwd: &str, caller: &Caller, env: &Env, now_ms: i64) -> Result<(), String> {
    let dir = stamp_dir(env).ok_or("claims done: the turn state folder is not a private directory of this user")?;
    sweep(&dir, now_ms);
    let file = jspath::join(Style::native(), &[&dir, &format!("{PREFIX}{}.json", new_nonce()?)]);
    let record = json!({ "done": { "session": caller.session, "agent": caller.agent }, "files": keys(cwd, files), "call": caller.call, "at": now_ms });
    if !write_exclusive(&file, &jstext::to_json(&record)) {
        return Err(format!("claims done: {file} could not be written"));
    }
    Ok(())
}

fn keys(cwd: &str, files: &[String]) -> Vec<String> {
    let mut keys: Vec<String> = files.iter().map(|file| key(cwd, file)).collect();
    keys.sort();
    keys.dedup();
    keys
}

/// The writer of a recorded call.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Writer {
    pub session: String,
    /// Empty for a main thread.
    pub agent: String,
}

/// The writer whose recorded call named exactly `files`, once. `None` too when records of different writers name them, which
/// all lapse: a run cannot tell which of them is its own.
pub fn take(files: &[String], cwd: &str, env: &Env, now_ms: i64) -> Option<Writer> {
    let wanted = json!(keys(cwd, files));
    let mut writers = std::collections::HashSet::new();
    let entries = fs::read_dir(stamp_dir(env)?).ok()?;
    for entry in entries.flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with(PREFIX)) {
        let Some(record) = fs::read(entry.path()).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()) else { continue };
        let said = |key: &str| record["done"][key].as_str().unwrap_or_default().to_string();
        let writer = Writer { session: said("session"), agent: said("agent") };
        let counts = record["files"] == wanted && record["at"].as_i64().is_some_and(|at| is_fresh(at, now_ms)) && !writer.session.is_empty();
        if counts && fs::remove_file(entry.path()).is_ok() {
            writers.insert(writer);
        }
    }
    let mut writers = writers.into_iter();
    writers.next().filter(|_| writers.next().is_none())
}

/// Drops the record of a call that another check refused.
pub fn forget(caller: &Caller, env: &Env) {
    let Some(entries) = stamp_dir(env).and_then(|dir| fs::read_dir(dir).ok()) else { return };
    for entry in entries.flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with(PREFIX)) {
        let record = fs::read(entry.path()).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        let is_it = record.is_some_and(|r| r["call"] == caller.call && r["done"]["session"] == caller.session && r["done"]["agent"] == caller.agent);
        if is_it {
            let _ = fs::remove_file(entry.path());
        }
    }
}
