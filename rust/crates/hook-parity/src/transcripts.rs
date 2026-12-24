//! Cases from the shell calls of this machine's session transcripts. A command is data: it goes into a payload and is
//! never run. Only the before-event is compared, in a fixture, and only calls whose every word is proved to stay inside
//! it, and that install no package, are used.
//! Nothing read is kept or printed but the one case that differs.

use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use hook_core::Check;
use kit_base::Env;
use regex::Regex;
use serde_json::Value;

use crate::shell::{seeded_pair, ShellCase};

/// How long one run compares cases before it stops and says how far it came.
const BUDGET: Duration = Duration::from_secs(120);
const SHELL_TOOLS: &[&str] = &["Bash", "PowerShell"];
/// What ends a word: blanks, quotes and the shell's punctuation, so a path behind any of them is read from its start.
const BREAKS: &str = "\"'`;&|()<>{}[]=,@^";
/// The one rooted word a case may hold.
const NOWHERE: &str = "/dev/null";
const WEB: &[&str] = &["http://", "https://"];

/// True when a word is proved to name nothing outside the folder it is read in: a web address, or a relative word with
/// no variable, home sign, drive, scheme, host or step up, and no path glued to a flag.
fn word_stays(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    if word == NOWHERE || WEB.iter().any(|scheme| lower.starts_with(scheme)) {
        return true;
    }
    let bytes = word.as_bytes();
    let drive = bytes.len() > 1 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    let glued = word.starts_with('-') && word.contains(['/', '\\']);
    !(word.starts_with(['/', '\\'])
        || drive
        || glued
        || word.contains(['$', '%', '~'])
        || word.contains(":/")
        || word.contains(":\\")
        || word.split(['/', '\\']).any(|part| part == ".."))
}

fn stays_inside(command: &str) -> bool {
    command.split(|c: char| c.is_whitespace() || BREAKS.contains(c)).all(word_stays)
}

/// A package install or add: `license-guard` looks each such package up at its registry, and a transcript's package
/// names are not sent anywhere.
const LOOKED_UP: &str = r"(?i)\b(?:npm|pnpm|yarn|cargo)\b[^;&|]*\s(?:install|i|add)\b";

/// Where the machine's transcripts are.
pub fn transcripts_root(env: &Env) -> PathBuf {
    let home = env.non_empty("CLAUDE_HOME").map(PathBuf::from).unwrap_or_else(|| Path::new(&env.home_dir()).join(".claude"));
    home.join("projects")
}

fn files_under(dir: &Path, found: &mut Vec<(SystemTime, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_under(&path, found);
        } else if path.extension().is_some_and(|e| e == "jsonl") {
            let changed = entry.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            found.push((changed, path));
        }
    }
}

/// The spellings a command may give the folder `cwd`: native, slashed and as Git Bash writes a drive.
fn spellings(cwd: &str) -> Vec<String> {
    let slashed = cwd.replace('\\', "/");
    let mut found = vec![cwd.to_string(), slashed.clone()];
    if let Some((drive, rest)) = slashed.split_once(":/") {
        found.push(format!("/{}/{rest}", drive.to_ascii_lowercase()));
    }
    found.retain(|s| s.len() > 3);
    found
}

/// `command` with each whole path at or under `folder` renamed to start at `.`.
fn renamed(command: &str, folder: &str) -> String {
    let boundary = |c: Option<char>| c.is_none_or(|c| c.is_whitespace() || BREAKS.contains(c));
    let mut out = String::new();
    let mut rest = command;
    while let Some(at) = rest.find(folder) {
        let (before, after) = (&rest[..at], &rest[at + folder.len()..]);
        out.push_str(before);
        let starts = boundary(out.chars().last());
        let ends = after.starts_with(['/', '\\']) || boundary(after.chars().next());
        out.push_str(if starts && ends { "." } else { folder });
        rest = after;
    }
    out + rest
}

/// The command with the recorded folder renamed to `.`, `None` unless every word of it is proved to stay in the
/// fixture and it installs no package a hook would look up.
fn inside(command: &str, cwd: &str, looked_up: &Regex) -> Option<String> {
    let command = spellings(cwd).iter().fold(command.to_string(), |text, folder| renamed(&text, folder));
    (stays_inside(&command) && !looked_up.is_match(&command)).then_some(command)
}

fn calls_of(line: &Value, looked_up: &Regex) -> Vec<ShellCase> {
    let cwd = line["cwd"].as_str().unwrap_or_default();
    let Some(content) = line["message"]["content"].as_array() else { return Vec::new() };
    content
        .iter()
        .filter_map(|part| {
            let tool = part["name"].as_str().filter(|t| part["type"] == "tool_use" && SHELL_TOOLS.contains(t))?;
            let command = inside(part["input"]["command"].as_str()?, cwd, looked_up)?;
            Some(ShellCase {
                name: "a transcript call".to_string(),
                command,
                tool: tool.to_string(),
                background: part["input"]["run_in_background"].as_bool().unwrap_or(false),
                agent: line["isSidechain"].as_bool().unwrap_or(false),
                refused_by: None,
            })
        })
        .collect()
}

/// Up to `limit` different shell calls under `root`, the newest transcripts first.
pub fn transcript_cases(root: &Path, limit: usize) -> Vec<ShellCase> {
    let looked_up = Regex::new(LOOKED_UP).expect("pattern");
    let mut files = Vec::new();
    files_under(root, &mut files);
    files.sort_by(|a, b| b.0.cmp(&a.0));
    let mut seen = BTreeSet::new();
    let mut cases = Vec::new();
    for (_, file) in files {
        let Ok(open) = fs::File::open(file) else { continue };
        for text in BufReader::new(open).lines().map_while(Result::ok) {
            if !text.contains("\"tool_use\"") {
                continue;
            }
            let Ok(line) = serde_json::from_str::<Value>(&text) else { continue };
            for case in calls_of(&line, &looked_up) {
                if cases.len() == limit {
                    return cases;
                }
                if seen.insert((case.tool.clone(), case.command.clone(), case.background, case.agent)) {
                    cases.push(case);
                }
            }
        }
    }
    cases
}

/// Compares the before-event of each transcript call, stopping at the first that fails or when the time is used up.
/// Answers how many it compared; panics with the one failing call.
pub fn check_transcripts(check: &dyn Check, root: &Path, limit: usize) -> usize {
    let cases = transcript_cases(root, limit);
    let pair = seeded_pair();
    let started = Instant::now();
    let mut compared = 0;
    for (i, case) in cases.iter().enumerate() {
        if started.elapsed() > BUDGET {
            break;
        }
        let report = pair.compare(check, |side| case.payload(i + 1, "PreToolUse", side));
        compared += 1;
        if let Err(why) = &report.verdict {
            panic!("{} call {:?}{}: {why}", case.tool, case.command, if case.agent { " of a subagent" } else { "" });
        }
    }
    println!("{compared} of {} transcript call(s) compared", cases.len());
    compared
}
