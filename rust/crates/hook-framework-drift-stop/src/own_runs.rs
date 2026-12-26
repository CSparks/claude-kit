//! An ended writer's own broker job or detached run: while one that names the crate of its file is queued or running,
//! the file is still the writer's (KIT-T2390). Each broker and each manifest is read once for all the files of a run of
//! the hook.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use hook_session_rules::handback::broker_dir;
use kit_broker::builds::detached_run::runs_dir;
use kit_broker::finished_log::{read_finished, Finished};
use serde_json::Value;

const RUNNING: &str = "running";

/// A queued job or running run with no end, and what it says it works on.
struct Open {
    agent: String,
    said: String,
}

struct Broker {
    open: Vec<Open>,
    finished: Vec<Finished>,
}

#[derive(Default)]
pub struct Runs {
    brokers: HashMap<String, Broker>,
    /// Folders above a written file, and whether each holds a broker.
    holding: HashMap<PathBuf, bool>,
    /// The crate names by a file's folder.
    crates: HashMap<PathBuf, Vec<String>>,
}

/// The names a run can call the crate of a folder by: the folder and the package name. Empty outside a crate.
fn crate_names(folder: &Path) -> Vec<String> {
    let found = folder.ancestors().find_map(|dir| Some((dir, std::fs::read_to_string(dir.join("Cargo.toml")).ok()?)));
    let Some((dir, manifest)) = found else { return Vec::new() };
    let package = manifest.lines().find_map(|line| line.trim().strip_prefix("name")?.trim_start().strip_prefix('='));
    let own = dir.file_name().map(|name| name.to_string_lossy().into_owned());
    own.into_iter().chain(package.map(|name| name.trim().trim_matches(['"', '\'']).to_string())).map(|n| n.to_lowercase()).collect()
}

fn names_one(text: &str, names: &[String]) -> bool {
    let text = text.to_lowercase();
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).any(|word| names.iter().any(|name| name == word))
}

/// The records of a folder written since `since_ms`; the listing tells the time, so an older one is never opened.
fn records(dir: &Path, since_ms: i64) -> impl Iterator<Item = Value> {
    let recent = move |entry: &std::fs::DirEntry| {
        let at = entry.metadata().and_then(|meta| meta.modified()).ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok());
        entry.path().extension().is_some_and(|end| end == "json") && at.is_some_and(|at| at.as_millis() as i64 >= since_ms)
    };
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten().filter(recent);
    entries.filter_map(|entry| serde_json::from_slice(&std::fs::read(entry.path()).ok()?).ok())
}

/// The commands and files of a queued job, else the command of a run record.
fn said(job: &Value) -> String {
    let commands = job["commands"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let files = job["files"].as_object().into_iter().flat_map(|files| files.keys().map(String::as_str));
    commands.chain(files).chain(job["command"].as_str()).collect::<Vec<_>>().join(" ")
}

/// A queued job stays in its lane until its result is written, so this covers one that runs. A run record written
/// before `since_ms` is too old to hold anything.
fn read_broker(root: &str, since_ms: i64) -> Broker {
    let dir = broker_dir(root);
    let finished = read_finished(&dir);
    let ended: HashSet<&str> = finished.iter().map(|line| line.job.as_str()).collect();
    let open_of = |job: &Value, agent: Option<&str>| {
        job["id"].as_str().filter(|id| !ended.contains(id))?;
        Some(Open { agent: agent?.to_string(), said: said(job) })
    };
    let lanes = std::fs::read_dir(Path::new(&dir).join("lanes")).into_iter().flatten().flatten().map(|lane| lane.path());
    let queued = std::iter::once(PathBuf::from(&dir)).chain(lanes).flat_map(|lane| records(&lane.join("queue"), 0));
    let mut open: Vec<Open> = queued.filter_map(|job| open_of(&job, job["agent"].as_str())).collect();
    let ran = records(Path::new(&runs_dir(root)), since_ms).filter(|run| run["status"] == RUNNING);
    open.extend(ran.filter_map(|run| open_of(&run, run["writer"].as_str().and_then(|writer| writer.split('|').nth(1)))));
    Broker { open, finished }
}

impl Runs {
    /// The folders whose broker may hold a run on `file`: the project and each folder above the file that has one.
    fn roots(&mut self, project: &str, file: &str) -> Vec<String> {
        let mut roots = vec![project.replace('\\', "/").to_lowercase()];
        for dir in Path::new(file).ancestors().skip(1) {
            let held = *self.holding.entry(dir.to_path_buf()).or_insert_with(|| dir.join("target").join("broker").is_dir());
            let root = dir.to_string_lossy().replace('\\', "/").to_lowercase();
            if held && !roots.contains(&root) {
                roots.push(root);
            }
        }
        roots
    }

    fn broker(&mut self, root: &str, since_ms: i64) -> &Broker {
        self.brokers.entry(root.to_string()).or_insert_with(|| read_broker(root, since_ms))
    }

    /// True while a job or run of `agent` that names the crate of `file` has no end.
    pub fn live(&mut self, project: &str, agent: &str, file: &str, since_ms: i64) -> bool {
        let mut said = Vec::new();
        for root in self.roots(project, file) {
            said.extend(self.broker(&root, since_ms).open.iter().filter(|open| open.agent == agent).map(|open| open.said.clone()));
        }
        let Some(folder) = Path::new(file).parent().filter(|_| !said.is_empty()) else { return false };
        let names = self.crates.entry(folder.to_path_buf()).or_insert_with(|| crate_names(folder));
        said.iter().any(|text| names_one(text, names))
    }

    /// "its run <id> ended: <verdict>" for the newest finished job or run of `agent` in the brokers over `file`.
    pub fn last_ended(&mut self, project: &str, agent: &str, file: &str, since_ms: i64) -> Option<String> {
        let mut newest: Option<(String, String)> = None;
        for root in self.roots(project, file) {
            let of_agent = self.broker(&root, since_ms).finished.iter().filter(|line| line.agent.as_deref() == Some(agent));
            let Some(line) = of_agent.max_by(|a, b| a.ts.cmp(&b.ts)) else { continue };
            if newest.as_ref().is_none_or(|(ts, _)| *ts < line.ts) {
                newest = Some((line.ts.clone(), format!("its run {} ended: {}", line.job, line.verdict)));
            }
        }
        newest.map(|(_, text)| text)
    }
}
