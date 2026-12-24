//! Background shells that never exited (hooks/orphan-shells.mjs). A `run_in_background` shell writes to
//! `<tmp>/claude/<project folder>/<session>/tasks/<id>.output` and ends the file with an end marker; one without a marker is
//! still running or its owner is gone. Pure reads, fail-open. `CLAUDE_KIT_TASKS_BASE` overrides `<tmp>/claude`,
//! `CLAUDE_KIT_TRANSCRIPTS_BASE` `~/.claude/projects`.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::UNIX_EPOCH;

use kit_base::jspath::{self, Style};
use kit_base::{jstext, stat_cache, Env};
use serde_json::Value;

use super::js;
use crate::exclusions::{exclude_footer, path_excluded};
use crate::js::pattern;
use crate::subagent_transcript::{checked_output, claude_home};

pub const CHECK_ID: &str = "orphan-shells";
pub const ORPHAN_AGE_MIN: i64 = 30;
const END_MARKS: &[&str] = &["[exited with code", "[killed]"];
const TAIL_BYTES: u64 = 512;
const COMMAND_CLIP: usize = 80;
const MS_PER_MIN: f64 = 60000.0;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The harness's directory name for a project root.
pub fn project_slug(root: &str) -> String {
    root.encode_utf16()
        .map(|unit| match u8::try_from(unit) {
            Ok(b) if b.is_ascii_alphanumeric() || b == b'-' => char::from(b),
            _ => '-',
        })
        .collect()
}

fn base_dir(env: &Env) -> String {
    env.non_empty("CLAUDE_KIT_TASKS_BASE").map_or_else(|| join(&[&env.temp_dir(), "claude"]), str::to_string)
}

/// Where session transcripts live, per project slug.
pub fn transcript_base(env: &Env) -> String {
    env.non_empty("CLAUDE_KIT_TRANSCRIPTS_BASE").map_or_else(|| join(&[&env.home_dir(), ".claude", "projects"]), str::to_string)
}

/// True when a task output file carries its end marker: its content can no longer change.
pub fn exited(file: &str) -> io::Result<bool> {
    let mut handle = File::open(file)?;
    let size = handle.metadata()?.len();
    handle.seek(SeekFrom::Start(size.saturating_sub(TAIL_BYTES)))?;
    let mut tail = Vec::new();
    handle.take(TAIL_BYTES).read_to_end(&mut tail)?;
    let tail = String::from_utf8_lossy(&tail);
    Ok(END_MARKS.iter().any(|mark| tail.contains(mark)))
}

fn children(dir: &str) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).map_or_else(|_| Vec::new(), |entries| entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect());
    names.sort();
    names
}

struct SessionDir {
    dir: String,
    session: String,
    slug_folder: bool,
}

/// The session folders of a project: under its slug-named folder, and under any other project folder that holds a folder
/// named by the session id, or for a project-wide list by one of the project's own session transcripts.
fn session_dirs(project: &str, session: Option<&str>, env: &Env) -> Vec<SessionDir> {
    let base = base_dir(env);
    let ours = |s: &String| match session {
        Some(wanted) => s == wanted,
        None => Path::new(&join(&[&transcript_base(env), project, &format!("{s}.jsonl")])).exists(),
    };
    let tasks = |folder: &str, s: String, slug_folder: bool| SessionDir { dir: join(&[&base, folder, &s, "tasks"]), session: s, slug_folder };
    let named = session.map_or_else(|| children(&join(&[&base, project])), |s| vec![s.to_string()]);
    let mut out: Vec<SessionDir> = named.into_iter().map(|s| tasks(project, s, true)).collect();
    for folder in children(&base).iter().filter(|p| *p != project) {
        out.extend(children(&join(&[&base, folder])).into_iter().filter(&ours).map(|s| tasks(folder, s, false)));
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Orphan {
    pub id: String,
    pub age_min: i64,
    pub command: String,
    pub session: String,
    pub tasks_dir: String,
    pub file: String,
    pub slug_folder: bool,
    /// Set by the verification pass, which names the process of a row.
    pub pid: Option<u32>,
    pub ppid: Option<u32>,
    pub cmdline: String,
    pub unverified: bool,
}

pub struct OrphanQuery<'a> {
    pub project: &'a str,
    /// None or empty lists every session of the project.
    pub session: Option<&'a str>,
    /// Restricts to these task ids.
    pub ids: Option<&'a [String]>,
    pub min_age_min: i64,
    pub commands: &'a HashMap<String, String>,
    pub now_ms: i64,
    pub skip: &'a dyn Fn(&str) -> bool,
}

fn started_ms(meta: &fs::Metadata) -> f64 {
    let modified = stat_cache::mtime_ms(meta);
    let born = meta.created().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
    if born == 0.0 {
        modified
    } else {
        born.min(modified)
    }
}

/// Never-exited background shells of a project or one session, oldest first.
pub fn orphan_shells(query: &OrphanQuery, env: &Env) -> Vec<Orphan> {
    let shell_output = pattern!(r"^(b[a-z0-9]{5,12})\.output$");
    let session = query.session.filter(|s| !s.is_empty());
    let mut out = Vec::new();
    for dir in session_dirs(query.project, session, env) {
        for name in children(&dir.dir) {
            let Some(id) = shell_output.captures(&name).map(|m| m[1].to_string()) else { continue };
            if query.ids.is_some_and(|ids| !ids.contains(&id)) || (query.skip)(&id) {
                continue;
            }
            let file = join(&[&dir.dir, &name]);
            // A file that vanished or cannot be read is skipped.
            let Ok(meta) = fs::metadata(&file) else { continue };
            let age_min = ((query.now_ms as f64 - started_ms(&meta)) / MS_PER_MIN).floor() as i64;
            if age_min < query.min_age_min || exited(&file).unwrap_or(true) {
                continue;
            }
            let command = query.commands.get(&id).filter(|c| !c.is_empty()).map_or_else(|| "(command unknown)".to_string(), String::clone);
            out.push(Orphan {
                id,
                age_min,
                command,
                session: dir.session.clone(),
                tasks_dir: dir.dir.clone(),
                file,
                slug_folder: dir.slug_folder,
                ..Orphan::default()
            });
        }
    }
    out.sort_by(|a, b| b.age_min.cmp(&a.age_min));
    out
}

fn text_of(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(blocks)) => blocks.iter().map(|b| b.get("text").and_then(Value::as_str).unwrap_or("")).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// Task id to command for every background shell the transcript started, including a foreground call the harness moved to
/// the background at its timeout.
pub fn shell_commands(transcript_path: &str) -> HashMap<String, String> {
    let task_id = pattern!(r"\bID:\s*([a-z0-9]+)");
    let moved = pattern!(r"moved to the background \(ID:\s*([a-z0-9]+)\)");
    let mut by_tool_use: HashMap<String, (String, bool)> = HashMap::new();
    let mut by_task = HashMap::new();
    let Ok(bytes) = fs::read(transcript_path) else { return by_task };
    for line in String::from_utf8_lossy(&bytes).split('\n') {
        let Ok(entry) = serde_json::from_str::<Value>(line) else { continue };
        let Some(content) = entry.pointer("/message/content").and_then(Value::as_array) else { continue };
        for block in content {
            let kind = block.get("type").and_then(Value::as_str);
            if kind == Some("tool_use") && block.get("name").and_then(Value::as_str) == Some("Bash") {
                let id = block.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                let command = block.pointer("/input/command").and_then(Value::as_str).unwrap_or("").to_string();
                let background = block.pointer("/input/run_in_background").and_then(Value::as_bool).unwrap_or(false);
                by_tool_use.insert(id, (command, background));
            }
            if kind != Some("tool_result") {
                continue;
            }
            let used = block.get("tool_use_id").and_then(Value::as_str).and_then(|id| by_tool_use.get(id));
            let Some((command, background)) = used else { continue };
            let text = text_of(block.get("content"));
            let reported = entry.pointer("/toolUseResult/backgroundTaskId").and_then(Value::as_str).filter(|s| !s.is_empty());
            let task = reported.map(str::to_string).or_else(|| {
                let form = if *background { task_id } else { moved };
                form.captures(&text).map(|m| m[1].to_string())
            });
            if let Some(task) = task {
                by_task.insert(task, command.clone());
            }
        }
    }
    by_task
}

fn clip(text: &str) -> String {
    js::utf16_prefix(text, COMMAND_CLIP)
}

/// A verified row names its process; one that could not be checked says so and names its output file.
fn owner_of(o: &Orphan) -> String {
    if let Some(pid) = o.pid.filter(|pid| *pid != 0) {
        let ppid = o.ppid.map_or_else(|| "undefined".to_string(), |p| p.to_string());
        return format!(" | pid {pid} (parent {ppid}), session {}, {}", o.session, clip(&js::collapse_space(&o.cmdline)));
    }
    if o.unverified {
        format!(" | unverified: no pid known, session {}, output {}", o.session, o.file)
    } else {
        String::new()
    }
}

pub fn orphan_lines(list: &[Orphan]) -> Vec<String> {
    list.iter()
        .map(|o| format!("ORPHAN SHELLS: {} {}m {}{}", o.id, o.age_min, clip(jstext::trim(&js::collapse_space(&o.command))), owner_of(o)))
        .collect()
}

/// The rows the shell kill may act on: those from the slug-named folder. A row found under a hashed folder is reported,
/// never killed.
pub fn killable(list: &[Orphan]) -> Vec<Orphan> {
    list.iter().filter(|o| o.slug_folder).cloned().collect()
}

/// True for a task id the project excluded under the orphan-shells check.
pub fn excluded_id(root: &str, id: &str) -> bool {
    path_excluded(root, CHECK_ID, &format!("{id}.output"))
}

fn field<'a>(payload: &'a Value, key: &str) -> Option<&'a str> {
    payload.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// Orphan shells the subagent behind a SubagentStop payload started and never closed.
pub fn subagent_orphans(payload: &Value, root: &str, now_ms: i64, env: &Env) -> Vec<Orphan> {
    let named = field(payload, "agent_transcript_path").or_else(|| field(payload, "agentTranscriptPath")).unwrap_or("");
    let commands = checked_output(named, &claude_home(env)).map(shell_commands).unwrap_or_default();
    if commands.is_empty() {
        return Vec::new();
    }
    let ids: Vec<String> = commands.keys().cloned().collect();
    let project = project_slug(field(payload, "cwd").unwrap_or(root));
    let skip = |id: &str| excluded_id(root, id);
    let query = OrphanQuery {
        project: &project,
        session: field(payload, "session_id"),
        ids: Some(&ids),
        min_age_min: 0,
        commands: &commands,
        now_ms,
        skip: &skip,
    };
    orphan_shells(&query, env)
}

/// The Stop-nag text for `list`, with the exclusion footer; `transcript` picks the footer's triage text.
pub fn nag_text(list: &[Orphan], transcript: &str) -> String {
    let lines: Vec<String> = orphan_lines(list).iter().map(|l| format!("  {l}")).collect();
    format!(
        "⚠ {} background shell(s) never exited — stop them (TaskStop) so they leave the task list:\n{}\n{}",
        list.len(),
        lines.join("\n"),
        exclude_footer(CHECK_ID, transcript)
    )
}
