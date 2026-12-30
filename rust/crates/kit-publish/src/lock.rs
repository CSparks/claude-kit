//! One publish per runtime folder. `<runtime>/publish.lock` names its holder: the process, its command line, folder and parent.
//! A holder that is gone, or whose number another program has now, holds nothing.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::thread;
use std::time::Duration;

use kit_base::iso_time::{date_parse, iso_string};
use kit_base::process_info::{process_info, ProcessInfo};
use kit_base::Clock;
use kit_broker::lock::{hostname, pid_alive};
use kit_store::command::Call;
use serde_json::{json, Value};

use crate::places::join;

const FILE: &str = "publish.lock";
/// What the command line of every publisher has, the JavaScript one too.
const PUBLISH: &str = "publish";
const TRIES: usize = 2;
/// How long a lock that was just made may be without its record.
const WRITTEN_AFTER: Duration = Duration::from_millis(500);
const MS_PER_MINUTE: f64 = 60_000.0;

/// The lock while it is held.
#[derive(Debug)]
pub struct Held {
    path: String,
    record: String,
}

impl Drop for Held {
    fn drop(&mut self) {
        // One taken over since is another's.
        if fs::read_to_string(&self.path).is_ok_and(|held| held == self.record) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(windows)]
fn parent_pid() -> Option<u32> {
    let own = std::process::id();
    kit_base::process_table::rows()?.into_iter().find(|row| row.pid == own).map(|row| row.parent)
}

#[cfg(unix)]
fn parent_pid() -> Option<u32> {
    Some(std::os::unix::process::parent_id())
}

fn own_record(call: &Call) -> String {
    let program = std::env::current_exe().map_or_else(|_| "kit".to_string(), |path| path.to_string_lossy().into_owned());
    let command = [&[program, PUBLISH.to_string()], &call.args[..]].concat().join(" ");
    json!({ "pid": std::process::id(), "host": hostname(), "since": iso_string(call.now_ms), "cwd": call.cwd, "command": command, "parentPid": parent_pid() }).to_string()
}

/// What runs under the number of a holder that still publishes: `None` when none does, an empty one when that cannot be read.
fn live(holder: &Value, call: &Call) -> Option<Option<ProcessInfo>> {
    let pid = holder["pid"].as_i64().filter(|_| holder["host"] == *hostname())?;
    if !pid_alive(pid) {
        return None;
    }
    let info = u32::try_from(pid).ok().and_then(|pid| process_info(pid, &call.cwd, &call.env));
    info.as_ref().is_none_or(|info| info.command.to_lowercase().contains(PUBLISH)).then_some(info)
}

fn refusal(path: &str, holder: &Value, info: Option<&ProcessInfo>, call: &Call) -> String {
    let clock = Clock::system();
    let text = |key: &str| holder[key].as_str();
    let since = text("since").unwrap_or("undefined");
    let ago = date_parse(since, clock.utc_offset_secs).map_or_else(String::new, |then| format!(", {} min ago", ((clock.now_ms - then) as f64 / MS_PER_MINUTE).round()));
    let command = info.map(|info| info.command.as_str()).or(text("command")).unwrap_or("unknown");
    let mut facts = vec![format!("pid {}", holder["pid"]), format!("since {since}{ago}"), format!("command \"{command}\"")];
    facts.extend(text("cwd").filter(|cwd| !cwd.is_empty()).map(|cwd| format!("started in {cwd}")));
    let parent = info.and_then(|info| info.parent_pid).or_else(|| holder["parentPid"].as_u64().and_then(|pid| u32::try_from(pid).ok()));
    facts.extend(parent.map(|pid| match process_info(pid, &call.cwd, &call.env) {
        Some(parent) => format!("parent pid {pid} \"{}\"", parent.command),
        None => format!("parent pid {pid}"),
    }));
    format!("another publish holds {path} ({}); wait for it to finish", facts.join("; "))
}

/// Takes the lock of the runtime folder, which this makes when it is not there.
pub fn take(runtime: &str, call: &Call) -> Result<Held, String> {
    let path = join(&[runtime, FILE]);
    let failed = |why: std::io::Error| format!("{path} cannot be taken: {why}");
    fs::create_dir_all(runtime).map_err(failed)?;
    let record = own_record(call);
    for _ in 0..TRIES {
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                let held = Held { path: path.clone(), record };
                file.write_all(held.record.as_bytes()).map_err(failed)?;
                return Ok(held);
            }
            Err(why) if why.kind() != ErrorKind::AlreadyExists => return Err(failed(why)),
            Err(_) => {}
        }
        let mut left = fs::read(&path).unwrap_or_default();
        if serde_json::from_slice::<Value>(&left).is_err() {
            thread::sleep(WRITTEN_AFTER);
            left = fs::read(&path).unwrap_or_default();
        }
        let holder = serde_json::from_slice(&left).unwrap_or(Value::Null);
        if let Some(info) = live(&holder, call) {
            return Err(refusal(&path, &holder, info.as_ref(), call));
        }
        // Somebody may have taken it over while its holder was looked up.
        if fs::read(&path).is_ok_and(|now| now == left) {
            fs::remove_file(&path).map_err(failed)?;
        }
    }
    Err(format!("could not take {path}"))
}
