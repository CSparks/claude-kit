//! An ended writer's own broker job or detached run: while one that names the crate of its file is queued or running,
//! the file is still the writer's (KIT-T2390).

use std::collections::HashSet;
use std::path::Path;

use hook_session_rules::handback::broker_dir;
use kit_broker::builds::detached_run::runs_dir;
use kit_broker::finished_log::read_finished;
use serde_json::Value;

const RUNNING: &str = "running";

/// The names a run can call the crate of `file` by: its folder and its package name. Empty outside a crate.
fn crate_names(file: &str) -> Vec<String> {
    let found = Path::new(file).ancestors().skip(1).find_map(|dir| Some((dir, std::fs::read_to_string(dir.join("Cargo.toml")).ok()?)));
    let Some((dir, manifest)) = found else { return Vec::new() };
    let package = manifest.lines().find_map(|line| line.trim().strip_prefix("name")?.trim_start().strip_prefix('='));
    let folder = dir.file_name().map(|name| name.to_string_lossy().into_owned());
    folder.into_iter().chain(package.map(|name| name.trim().trim_matches(['"', '\'']).to_string())).map(|n| n.to_lowercase()).collect()
}

fn names_one(text: &str, names: &[String]) -> bool {
    let text = text.to_lowercase();
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).any(|word| names.iter().any(|name| name == word))
}

/// The folders whose broker may hold a run on `file`: the project and each folder above the file that has one.
fn roots(project: &str, file: &str) -> Vec<String> {
    let above = Path::new(file).ancestors().skip(1).filter(|dir| dir.join("target").join("broker").is_dir());
    std::iter::once(project.to_string()).chain(above.map(|dir| dir.to_string_lossy().into_owned())).collect()
}

fn json_files(dir: &Path) -> impl Iterator<Item = Value> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries.filter(|entry| entry.path().extension().is_some_and(|end| end == "json")).filter_map(|entry| serde_json::from_slice(&std::fs::read(entry.path()).ok()?).ok())
}

/// The commands and files of a queued job, else the command of a run record.
fn said(job: &Value) -> String {
    let commands = job["commands"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let files = job["files"].as_object().into_iter().flat_map(|files| files.keys().map(String::as_str));
    commands.chain(files).chain(job["command"].as_str()).collect::<Vec<_>>().join(" ")
}

/// True while a job or run of `agent` that names the crate of `file` has no end.
pub fn live(project: &str, agent: &str, file: &str) -> bool {
    let names = crate_names(file);
    if names.is_empty() {
        return false;
    }
    roots(project, file).iter().any(|root| {
        let broker = broker_dir(root);
        let ended: HashSet<String> = read_finished(&broker).into_iter().map(|line| line.job).collect();
        let open = |job: &Value| job["id"].as_str().is_some_and(|id| !ended.contains(id)) && names_one(&said(job), &names);
        let lanes = std::fs::read_dir(Path::new(&broker).join("lanes")).into_iter().flatten().flatten().map(|lane| lane.path());
        let queued = std::iter::once(Path::new(&broker).to_path_buf()).chain(lanes).any(|lane| {
            json_files(&lane.join("queue")).any(|job| job["agent"] == agent && open(&job))
        });
        let ran_by = |run: &Value| run["writer"].as_str().and_then(|writer| writer.split('|').nth(1)) == Some(agent);
        queued || json_files(Path::new(&runs_dir(root))).any(|run| run["status"] == RUNNING && ran_by(&run) && open(&run))
    })
}

/// "run <id> ended: <verdict>" for the newest finished job or run of `agent` in the brokers over `file`.
pub fn last_ended(project: &str, agent: &str, file: &str) -> Option<String> {
    let finished = roots(project, file).iter().flat_map(|root| read_finished(&broker_dir(root))).collect::<Vec<_>>();
    let newest = finished.into_iter().filter(|line| line.agent.as_deref() == Some(agent)).max_by(|a, b| a.ts.cmp(&b.ts))?;
    Some(format!("its run {} ended: {}", newest.job, newest.verdict))
}
