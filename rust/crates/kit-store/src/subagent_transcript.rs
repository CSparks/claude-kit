//! Where a delegated agent shows it is alive (hooks/lib/subagent-transcript.mjs): its subagent transcripts under the
//! Claude home, and a non-empty `outputFile`. A `row` is one roster row.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::panic::resume_unwind;
use std::sync::{Arc, OnceLock};
use std::thread;

use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::{jstext, local_files, stat_cache, Env};
use serde_json::{Map, Value};

use crate::folder_names::names_in;

pub const LIVE_WINDOW_MS: f64 = 30.0 * 60.0 * 1000.0;
const TAIL_BYTES: u64 = 16 * 1024;
const INTERRUPTED: &str = "[Request interrupted by user";

/// Where agent output lives: the Claude home, and the `claude` folders of the temp folders the harness writes in.
#[derive(Clone, Debug)]
pub struct ClaudeDirs {
    /// `CLAUDE_HOME`, else `<home>/.claude`.
    pub home: String,
    /// `CLAUDE_CONFIG_DIR`, where the harness writes transcripts when it is set.
    config: Option<String>,
    temps: Vec<String>,
    /// The agent transcripts of every session by file name, listed at the first question and shared by one event.
    transcripts: Arc<OnceLock<HashMap<String, Vec<String>>>>,
    /// The output folders with their links followed, shared the same way.
    roots: Arc<OnceLock<Roots>>,
    /// The environment the listing's time is told to.
    env: Env,
}

pub fn claude_home(env: &Env) -> ClaudeDirs {
    let home = match env.non_empty("CLAUDE_HOME") {
        Some(dir) => dir.to_string(),
        None => jspath::join(Style::native(), &[&env.home_dir(), ".claude"]),
    };
    let mut temps = vec![env.temp_dir()];
    temps.extend(env.non_empty("CLAUDE_CODE_TMPDIR").map(str::to_string));
    if !env.is_windows() {
        temps.push("/tmp".into());
    }
    let transcripts = env.once("agent-transcripts", &home, |_| Arc::default());
    let config = env.non_empty("CLAUDE_CONFIG_DIR").map(str::to_string);
    let roots = env.once("agent-roots", &format!("{home}\0{config:?}\0{temps:?}"), |_| Arc::default());
    ClaudeDirs { home, config, temps, transcripts, roots, env: env.clone() }
}

impl ClaudeDirs {
    /// Every folder a harness keeps transcripts under.
    pub fn homes(&self) -> impl Iterator<Item = &str> {
        std::iter::once(&self.home).chain(&self.config).map(String::as_str)
    }
}

/// The folders agent output lives under, in the form paths are compared in: following their links costs more than the
/// question they answer, so one event follows them once.
#[derive(Debug, Default)]
pub struct Roots {
    homes: Vec<String>,
    temps: Vec<String>,
}

fn roots_of(dirs: &ClaudeDirs) -> &Roots {
    let resolved = |dir: &str| canonical(dir).trim_end_matches('/').to_string();
    dirs.roots.get_or_init(|| Roots {
        homes: std::iter::once(&dirs.home).chain(&dirs.config).map(|dir| resolved(dir)).collect(),
        temps: dirs.temps.iter().map(|dir| resolved(dir)).collect(),
    })
}

/// The output file or transcript a roster row or a hook payload names, when it is a local file where agent output
/// lives. Every reader of such a path takes it from here.
pub fn checked_output<'a>(path: &'a str, dirs: &ClaudeDirs) -> Option<&'a str> {
    (!path.is_empty() && is_agent_output(path, dirs)).then_some(path)
}

/// An agent or session id names a file: no separator and no `..`.
pub fn is_id(id: &str) -> bool {
    !id.is_empty() && !id.contains("..") && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.@-".contains(&b))
}

fn agent_id(row: &Value) -> Option<&str> {
    Some(text(row, "id")).filter(|id| is_id(id))
}

/// The path with `.` and `..` collapsed and links followed, in the form paths are compared in.
fn canonical(path: &str) -> String {
    let collapsed = jspath::resolve(Style::native(), path, &[]);
    let real = jspath::realpath(&collapsed).unwrap_or(collapsed);
    let slashed = jspath::slashed(&real);
    if cfg!(windows) { slashed.to_lowercase() } else { slashed }
}

/// Is a roster's `outputFile` a local file where agent output lives. A network or device path is never touched.
fn is_agent_output(path: &str, dirs: &ClaudeDirs) -> bool {
    // The given text first, so nothing remote is opened; then the resolved path, since a local link can lead away.
    if !is_local(path, Style::native()) {
        return false;
    }
    let target = canonical(path);
    if !is_local(&target, Style::native()) {
        return false;
    }
    let under = |dir: &str| target.strip_prefix(dir).and_then(|rest| rest.strip_prefix('/'));
    let roots = roots_of(dirs);
    roots.homes.iter().any(|home| under(home).is_some())
        || roots.temps.iter().any(|temp| under(temp).is_some_and(|rest| rest.split('/').next().is_some_and(|first| first.starts_with("claude"))))
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn dirs_in(dir: &str) -> Vec<String> {
    names_in(dir).folders.iter().map(|name| join(&[dir, name])).collect()
}

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or("")
}

fn transcript_name(id: &str) -> String {
    format!("agent-{id}.jsonl")
}

/// Folders listed at once: a machine holds a hundred session folders, and each listing waits on the disk.
const LISTERS: usize = 8;

/// `each` of every item, in the items' order, on up to [`LISTERS`] threads.
pub(crate) fn spread<R: Send>(items: &[String], each: impl Fn(&str) -> R + Sync) -> Vec<R> {
    let share = items.len().div_ceil(LISTERS).max(1);
    thread::scope(|scope| {
        let parts: Vec<_> = items.chunks(share).map(|part| scope.spawn(|| part.iter().map(|item| each(item)).collect::<Vec<R>>())).collect();
        parts.into_iter().flat_map(|part| part.join().unwrap_or_else(|panic| resume_unwind(panic))).collect()
    })
}

fn all_transcripts(home: &str) -> HashMap<String, Vec<String>> {
    let mut found: HashMap<String, Vec<String>> = HashMap::new();
    let sessions: Vec<String> = spread(&dirs_in(&join(&[home, "projects"])), dirs_in).into_iter().flatten().collect();
    let listed = spread(&sessions, |session| {
        let dir = join(&[session, "subagents"]);
        let names = names_in(&dir);
        (dir, names)
    });
    for (dir, names) in &listed {
        for name in &names.others {
            found.entry(file_key(name)).or_default().push(join(&[dir, name]));
        }
    }
    found
}

/// Windows finds a file whatever the case of its name.
fn file_key(name: &str) -> String {
    if cfg!(windows) { name.to_lowercase() } else { name.to_string() }
}

fn subagent_files(id: &str, dirs: &ClaudeDirs) -> Vec<String> {
    dirs.transcripts.get_or_init(|| dirs.env.timed("any.walk", || all_transcripts(&dirs.home))).get(&file_key(&transcript_name(id))).cloned().unwrap_or_default()
}

fn mtime(path: &str) -> Option<f64> {
    local_files::metadata(path).ok().map(|m| stat_cache::mtime_ms(&m))
}

/// Is the agent's transcript in that session's own subagent folder, where a message resumes it from.
pub fn in_session(row: &Value, session_id: &str, dirs: &ClaudeDirs) -> bool {
    let Some(id) = agent_id(row) else {
        return false;
    };
    // The event's listing answers, so the project folders are not walked again for each agent.
    let folder = file_key(&format!("{session_id}/subagents/{}", transcript_name(id)));
    is_id(session_id)
        && subagent_files(id, dirs).iter().any(|path| file_key(&jspath::slashed(path)).strip_suffix(&folder).is_some_and(|above| above.ends_with('/')))
}

/// Whether any project holds the session's transcript or folder.
pub fn has_session(session_id: &str, dirs: &ClaudeDirs) -> bool {
    let held = |project: &String| ["", ".jsonl"].iter().any(|end| fs::exists(join(&[project, &format!("{session_id}{end}")])).unwrap_or(false));
    is_id(session_id) && dirs_in(&join(&[&dirs.home, "projects"])).iter().any(held)
}

/// Every written transcript of the agent.
pub fn transcript_paths(row: &Value, dirs: &ClaudeDirs) -> Vec<String> {
    let mut paths = agent_id(row).map_or_else(Vec::new, |id| subagent_files(id, dirs));
    if let Some(output) = checked_output(text(row, "outputFile"), dirs).filter(|out| local_files::metadata(out).is_ok_and(|m| m.len() > 0)) {
        paths.push(output.to_string());
    }
    paths
}

/// The newest modification time among the transcripts.
pub fn last_activity_ms(row: &Value, dirs: &ClaudeDirs) -> Option<f64> {
    transcript_paths(row, dirs).iter().map(|p| mtime(p).unwrap_or(0.0)).reduce(f64::max)
}

pub fn is_live(row: &Value, now_ms: i64, dirs: &ClaudeDirs) -> bool {
    last_activity_ms(row, dirs).is_some_and(|last| now_ms as f64 - last <= LIVE_WINDOW_MS)
}

/// The text of the file's last `most` bytes.
pub fn tail_text(path: &str, most: u64) -> std::io::Result<String> {
    let mut file = local_files::open(path)?;
    let size = file.metadata()?.len();
    let length = size.min(most);
    file.seek(SeekFrom::Start(size - length))?;
    let mut bytes = Vec::new();
    file.take(length).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Enough of a transcript's end to hold the calls of the message under way.
const MESSAGE_TAIL_BYTES: u64 = 4 * 1024 * 1024;

/// What the transcript tells of the message that sends a call. The harness may write the call itself only after its
/// hooks ran; the request that began the message is written long before.
#[derive(Debug, Default, PartialEq)]
pub struct Sent {
    /// The message's id; None while the transcript does not hold the call.
    pub message: Option<String>,
    /// When the newest request to the model was made; None for a harness that notes none.
    pub requested: Option<String>,
}

/// What the transcript at `path` tells of the call `tool_use_id`.
pub fn sent(path: &str, tool_use_id: &str) -> Sent {
    let Ok(tail) = tail_text(path, MESSAGE_TAIL_BYTES) else { return Sent::default() };
    let entries = |mark: &str| {
        let mark = mark.to_string();
        tail.lines().rev().filter(move |line| line.contains(&mark)).filter_map(|line| serde_json::from_str::<Value>(line).ok())
    };
    let message = (!tool_use_id.is_empty()).then(|| {
        entries(tool_use_id).find_map(|entry| {
            let message = entry.get("message")?;
            let sends = message.get("content")?.as_array()?.iter().any(|block| text(block, "type") == "tool_use" && text(block, "id") == tool_use_id);
            sends.then(|| message.get("id")?.as_str().map(str::to_string))?
        })
    });
    let requested = entries("\"api-request\"").find(|entry| text(entry, "type") == "api-request").and_then(|entry| entry.get("timestamp")?.as_str().map(str::to_string));
    Sent { message: message.flatten(), requested }
}


/// The calls of one message that write a file.
pub struct MessageEdits {
    /// The id of the message.
    pub message: String,
    /// The files they name, as sent.
    pub files: Vec<String>,
    /// Whether one of them has already succeeded.
    pub landed: bool,
    /// The files of the other calls that have no result yet.
    pub pending: Vec<String>,
    /// What the calls sent after this one ask for, in their order, where they have no result yet.
    pub later: Vec<Map<String, Value>>,
    /// What every other call asks for, sent before or after this one, apart from those that failed.
    pub others: Vec<Map<String, Value>>,
}

/// The reach of the look for the other edits of a message.
const EDITS_TAIL_BYTES: u64 = 512 * 1024;

/// The edits the transcript at `path` holds of the message that sends `tool_use_id`; None while it does not hold that
/// call. Calls the model has not finished sending are not in it.
pub fn message_edits(path: &str, tool_use_id: &str) -> Option<MessageEdits> {
    if tool_use_id.is_empty() {
        return None;
    }
    let tail = tail_text(path, EDITS_TAIL_BYTES).ok()?;
    let parsed = |line: &str| serde_json::from_str::<Value>(line).ok();
    let blocks = |entry: &Value| entry.get("message").and_then(|m| m.get("content")).and_then(Value::as_array).cloned().unwrap_or_default();
    let id_of = |entry: &Value| entry.get("message").and_then(|m| m.get("id")).and_then(Value::as_str).map(str::to_string);
    let message = tail.lines().rev().filter(|line| line.contains(tool_use_id)).filter_map(parsed).find_map(|entry| {
        let sends = blocks(&entry).iter().any(|block| text(block, "type") == "tool_use" && text(block, "id") == tool_use_id);
        sends.then(|| id_of(&entry))?
    })?;
    let (mut ids, mut files, mut inputs) = (Vec::new(), Vec::new(), Vec::new());
    for entry in tail.lines().filter(|line| line.contains(&message)).filter_map(parsed).filter(|entry| id_of(entry).as_deref() == Some(&message)) {
        for block in blocks(&entry) {
            let input = block.get("input");
            let Some(file) = input.and_then(|i| i.get("file_path").or_else(|| i.get("path"))).and_then(Value::as_str) else { continue };
            if text(&block, "type") == "tool_use" && matches!(text(&block, "name"), "Edit" | "Write" | "MultiEdit") {
                ids.push(text(&block, "id").to_string());
                files.push(file.to_string());
                inputs.push(input.and_then(Value::as_object).cloned().unwrap_or_default());
            }
        }
    }
    let answers = tail.lines().filter(|line| line.contains("\"tool_result\"") && ids.iter().any(|id| line.contains(id.as_str()))).filter_map(parsed);
    let results: Vec<Value> = answers.flat_map(|entry| blocks(&entry)).filter(|block| text(block, "type") == "tool_result").collect();
    let answers_one = |block: &Value| ids.iter().any(|id| id == text(block, "tool_use_id"));
    let landed = results.iter().any(|block| block.get("is_error").and_then(Value::as_bool) != Some(true) && answers_one(block));
    let waiting = |id: &String| id != tool_use_id && !results.iter().any(|block| text(block, "tool_use_id") == id);
    let pending = ids.iter().zip(&files).filter(|(id, _)| waiting(id)).map(|(_, file)| file.clone()).collect();
    let behind = ids.iter().position(|id| id == tool_use_id).map_or(ids.len(), |own| own + 1);
    let failed = |id: &String| results.iter().any(|block| text(block, "tool_use_id") == id && block.get("is_error").and_then(Value::as_bool) == Some(true));
    let others = ids.iter().zip(&inputs).filter(|(id, _)| *id != tool_use_id && !failed(id)).map(|(_, input)| input.clone()).collect();
    let later = ids.iter().zip(inputs).skip(behind).filter(|(id, _)| waiting(id)).map(|(_, input)| input).collect();
    Some(MessageEdits { message, files, landed, pending, later, others })
}

/// The non-blank lines of the file's last 16 KiB.
fn tail_lines(path: &str) -> std::io::Result<Vec<String>> {
    Ok(tail_text(path, TAIL_BYTES)?.split('\n').map(jstext::trim).filter(|l| !l.is_empty()).map(str::to_string).collect())
}

pub fn last_entry(path: &str) -> std::io::Result<String> {
    Ok(tail_lines(path)?.pop().unwrap_or_default())
}

fn interruption(entry: &Value) -> bool {
    if text(entry, "type") != "user" {
        return false;
    }
    match entry.get("message").and_then(|m| m.get("content")) {
        Some(Value::String(content)) => content.starts_with(INTERRUPTED),
        Some(Value::Array(blocks)) => blocks.iter().any(|b| text(b, "type") == "text" && text(b, "text").starts_with(INTERRUPTED)),
        _ => false,
    }
}

fn has_message(entry: &Value) -> bool {
    match entry.get("message") {
        None | Some(Value::Null | Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(_) => true,
    }
}

/// True when the freshest subagent transcript ends on the harness's interruption turn. The last entry carrying a
/// message decides; a torn or oversized last line reads as not stopped.
pub fn stopped_by_harness(row: &Value, dirs: &ClaudeDirs) -> bool {
    let files = agent_id(row).map_or_else(Vec::new, |id| subagent_files(id, dirs));
    let mut freshest: Option<(f64, &String)> = None;
    for file in &files {
        let Some(at) = mtime(file) else {
            return false;
        };
        if freshest.is_none_or(|(best, _)| at > best) {
            freshest = Some((at, file));
        }
    }
    let Some(lines) = freshest.and_then(|(_, file)| tail_lines(file).ok()) else {
        return false;
    };
    for line in lines.iter().rev() {
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            return false;
        };
        if has_message(&entry) {
            return interruption(&entry);
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_session_folder_is_listed_and_in_the_folders_order() {
        let home = std::env::temp_dir().join(format!("kit-all-transcripts-{}", std::process::id()));
        for project in 0..5 {
            for session in 0..7 {
                let dir = home.join(format!("projects/p{project}/s-{session}/subagents"));
                fs::create_dir_all(&dir).expect("made");
                fs::write(dir.join("agent-a1.jsonl"), "").expect("written");
            }
        }
        let found = all_transcripts(&home.to_string_lossy());
        let paths: Vec<String> = found["agent-a1.jsonl"].iter().map(|path| jspath::slashed(path)).collect();
        let mut ordered = paths.clone();
        ordered.sort();
        assert_eq!((paths.len(), &paths), (35, &ordered));
        fs::remove_dir_all(&home).expect("removed");
    }

    #[test]
    fn an_agent_is_in_the_session_whose_subagent_folder_holds_its_transcript() {
        let home = std::env::temp_dir().join(format!("kit-in-session-{}", std::process::id()));
        fs::create_dir_all(home.join("projects/p1/s-1/subagents")).expect("made");
        fs::write(home.join("projects/p1/s-1/subagents/agent-a1.jsonl"), "").expect("written");
        let env = Env::from_pairs([("CLAUDE_HOME", home.to_string_lossy().as_ref())]).for_event();
        let held = |session: &str, id: &str| in_session(&serde_json::json!({ "id": id }), session, &claude_home(&env));
        assert!(held("s-1", "a1"));
        assert!(["s-1", "s-2", ".."].map(|id| has_session(id, &claude_home(&env))) == [true, false, false]);
        assert!(!held("s-2", "a1") && !held("1", "a1") && !held("s-1", "a2") && !held("", "a1"));
        fs::remove_dir_all(&home).expect("removed");
    }
}
