//! The test files a publish owes, run by hand on an export. `<runtime>/publish-followup.json` records them:
//! `{ sha, files, state: "pending" | "passed" | "failed", failed, pid, startedAt, finishedAt }`.

use std::fs;
use std::time::Instant;

use kit_base::iso_time::iso_string;
use kit_base::jspath::{self, Style};
use kit_base::{Clock, Env};
use kit_broker::lock::pid_alive;
use kit_store::command::{Answer, Call};
use kit_store::questions::runtime_publish_guard::{remove_scratch, stop_processes_under, sweep_scratch};
use serde_json::{Map, Value};

use crate::children::{git, git_in_export, shown};
use crate::export::{export, link_modules};
use crate::places::join;

const FILE: &str = "publish-followup.json";
const NPM: &str = if cfg!(windows) { "npm.cmd" } else { "npm" };

type Record = Map<String, Value>;

fn read(runtime: &str) -> Option<Record> {
    serde_json::from_slice(&fs::read(join(&[runtime, FILE])).ok()?).ok()
}

fn write(runtime: &str, record: &Record) -> Result<(), String> {
    let file = join(&[runtime, FILE]);
    let text = serde_json::to_string_pretty(record).map_err(|why| why.to_string())?;
    kit_base::whole_write::write(&file, text + "\n").map_err(|why| format!("{file} cannot be written: {why}"))
}

fn strings(list: Option<&Value>) -> Vec<String> {
    list.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

/// What a new run covers: the files that failed, else all.
fn files_of(record: &Record) -> Vec<String> {
    let failed = strings(record.get("failed"));
    if failed.is_empty() { strings(record.get("files")) } else { failed }
}

/// The export as a repository of one commit, never of the real history. It takes the tree from the objects of `repo`.
fn as_repository(repo: &str, dir: &str, sha: &str, reference: &str, env: &Env) -> Result<(), String> {
    let own = |args: &[&str]| git_in_export(dir, args, env).map(|out| out.trim().to_string());
    own(&["init", "-q", "-b", "main"])?;
    let objects = git(repo, &["rev-parse", "--path-format=absolute", "--git-path", "objects"], env)?;
    let alternates = join(&[dir, ".git", "objects", "info", "alternates"]);
    fs::write(&alternates, format!("{}\n", objects.trim())).map_err(|why| format!("{alternates} cannot be written: {why}"))?;
    let tree = git(repo, &["rev-parse", &format!("{reference}^{{tree}}")], env)?;
    let commit = own(&["commit-tree", tree.trim(), "-m", &format!("export of {sha}")])?;
    own(&["update-ref", "refs/heads/main", &commit])?;
    own(&["read-tree", "HEAD"]).map(drop)
}

/// Runs exactly `files` with the suite of the export `dir`; those that failed.
fn failed_of(repo: &str, dir: &str, files: &[String], env: &Env) -> Result<Vec<String>, String> {
    let lists = std::env::temp_dir().join(format!("kit-publish-{}", std::process::id()));
    let named = |name: &str| lists.join(name).to_string_lossy().into_owned();
    let (asked, failed) = (named("files.json"), named("files.json.failed"));
    fs::create_dir_all(&lists).and_then(|()| fs::write(&asked, Value::from(files).to_string())).map_err(|why| format!("{asked} cannot be written: {why}"))?;
    let mut env = env.clone();
    env.set("KIT_TEST_TIMES", &join(&[repo, ".cache", "test-times.json"]));
    env.set("KIT_TEST_FILES", &asked);
    env.set("KIT_TEST_FAILED_FILE", &failed);
    let ended = shown(NPM, &["test"], dir, &env);
    let red = strings(fs::read(&failed).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).as_ref());
    // Two small files in the system's own folder for such.
    let _ = fs::remove_dir_all(&lists);
    match ended? {
        code if code != 0 && red.is_empty() => Err(format!("the follow-up run exited {code} without naming a failed file")),
        _ => Ok(red),
    }
}

/// How long each step of a run took, as they are printed.
#[derive(Default)]
struct Laps(Vec<String>);

impl Laps {
    fn lap<T>(&mut self, name: &str, step: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let done = step();
        self.0.push(format!("{name} {:.1}s", started.elapsed().as_secs_f64()));
        done
    }
}

/// Runs `files` in an export of `reference` beside the checkout, outside any git tree, and removes it.
fn on_an_export(call: &Call, repo: &str, sha: &str, reference: &str, files: &[String]) -> (Result<Vec<String>, String>, String) {
    let env = &call.env;
    let parent = jspath::dirname(Style::native(), repo);
    let scratch = join(&[&parent, &format!(".kit-verify-{sha}-{}", std::process::id())]);
    let stop = |dirs: &[String]| stop_processes_under(dirs, &call.cwd, env);
    let sweep = || sweep_scratch(&parent, &|pid| i64::try_from(pid).is_ok_and(pid_alive), &stop);
    let mut laps = Laps::default();
    laps.lap("sweep", sweep);
    let made = laps.lap("export", || {
        export(repo, &scratch, reference, env)?;
        as_repository(repo, &scratch, sha, reference, env)?;
        link_modules(repo, &scratch)
    });
    let ran = made.and_then(|()| laps.lap("suite", || failed_of(repo, &scratch, files, env)));
    laps.lap("stop", || stop(std::slice::from_ref(&scratch)));
    let is_gone = laps.lap("remove", || remove_scratch(&parent, &scratch));
    laps.lap("sweep", sweep);
    let left = if is_gone { String::new() } else { format!("runtime-publish: {scratch} is left for the next run to remove\n") };
    (ran, format!("runtime-publish phases: {}\n{left}", laps.0.join(", ")))
}

/// Runs what the last publish still owes on an export of `reference`, else HEAD, and records what came of it.
pub fn run(call: &Call, repo: &str, runtime: &str, reference: Option<&str>) -> Result<Answer, String> {
    let mut record = read(runtime).ok_or("no publish follow-up is recorded")?;
    record.insert("pid".to_string(), std::process::id().into());
    write(runtime, &record)?;
    let sha = match reference {
        Some(reference) => reference.to_string(),
        None => git(repo, &["rev-parse", "--short", "HEAD"], &call.env)?.trim().to_string(),
    };
    let files = files_of(&record);
    let (ran, stderr) = on_an_export(call, repo, &sha, reference.unwrap_or("HEAD"), &files);
    let mut out = Answer { stderr, ..Answer::default() };
    call.tell(&mut out);
    let red = ran?;
    record.insert("state".to_string(), if red.is_empty() { "passed" } else { "failed" }.into());
    record.insert("failed".to_string(), red.as_slice().into());
    record.insert("finishedAt".to_string(), iso_string(Clock::system().now_ms).into());
    write(runtime, &record)?;
    out.stdout = if red.is_empty() { format!("follow-up passed: {} file(s)\n", files.len()) } else { format!("follow-up FAILED: {}\n", red.join(", ")) };
    out.code = i32::from(!red.is_empty());
    Ok(out)
}
