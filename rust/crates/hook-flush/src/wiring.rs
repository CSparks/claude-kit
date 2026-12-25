//! Names the gates `hooks.json` lists for Stop and PreToolUse that a session never ran (hooks/lib/gate-wiring.mjs): a
//! session loads its wiring once, at start. Under the resident service `hooks.json` names no gate, so this says nothing.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, SystemTime};

use hook_core::heartbeat::{safe, session_dir};
use hook_core::Call;
use hook_reply_rules::stop::{field, set};
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use regex::Regex;
use serde_json::Value;

const MIN_STOPS: usize = 3;
const MIN_LIVE_STOPS: u64 = 2;
const LISTED_MAX: usize = 6;
const STOP_SUMMARY: &[u8] = br#""subtype":"stop_hook_summary""#;
const STALE_DIR: Duration = Duration::from_secs(14 * 24 * 60 * 60);

struct Gate {
    event: &'static str,
    script: String,
    matcher: Option<String>,
}

fn expected(call: &Call) -> Vec<Gate> {
    let hooks = jspath::join(Style::native(), &[&call.kit_root, "hooks"]);
    let Some(text) = call.file_text(&jspath::join(Style::native(), &[&hooks, "hooks.json"])) else { return Vec::new() };
    let (Ok(wiring), Ok(launched)) = (serde_json::from_str::<Value>(&text), Regex::new(r#"compat-run\.mjs"?\s+([a-z0-9-]+\.mjs)"#)) else {
        return Vec::new();
    };
    let present: HashSet<String> = fs::read_dir(&hooks).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
    let mut gates = Vec::new();
    for event in ["Stop", "PreToolUse"] {
        for group in wiring["hooks"][event].as_array().into_iter().flatten() {
            let matcher = group["matcher"].as_str().filter(|m| !m.is_empty());
            for hook in group["hooks"].as_array().into_iter().flatten() {
                let script = launched.captures(hook["command"].as_str().unwrap_or("")).map(|m| m[1].to_string());
                if let Some(script) = script.filter(|s| present.contains(s)) {
                    gates.push(Gate { event, script, matcher: matcher.map(str::to_string) });
                }
            }
        }
    }
    gates
}

fn covered(matcher: Option<&str>, seen: &[String]) -> bool {
    match matcher {
        None => !seen.is_empty(),
        Some(matcher) => Regex::new(&format!("^(?:{matcher})$")).is_ok_and(|re| seen.iter().any(|tool| re.is_match(tool))),
    }
}

/// Counts this stop; long-dead session folders are dropped at a session's first.
fn count_stop(dir: &str) -> u64 {
    let file = jspath::join(Style::native(), &[dir, "stops"]);
    let counted = fs::create_dir_all(dir)
        .and_then(|()| OpenOptions::new().append(true).create(true).open(&file))
        .and_then(|mut file| {
            file.write_all(b".")?;
            file.metadata()
        });
    let stops = counted.map_or(0, |meta| meta.len());
    if stops == 1 {
        prune(&jspath::dirname(Style::native(), dir));
    }
    stops
}

fn prune(root: &str) {
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let idle = entry.metadata().and_then(|meta| meta.modified()).ok().and_then(|at| SystemTime::now().duration_since(at).ok());
        if idle.is_some_and(|idle| idle > STALE_DIR) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn stop_rows(transcript: &str) -> usize {
    if !is_local(transcript, Style::native()) {
        return 0;
    }
    fs::read(transcript).map_or(0, |bytes| bytes.windows(STOP_SUMMARY.len()).filter(|window| *window == STOP_SUMMARY).count())
}

fn listed(names: &[String]) -> String {
    match names.len() > LISTED_MAX {
        true => format!("{} and {} more", names[..LISTED_MAX].join(", "), names.len() - LISTED_MAX),
        false => names.join(", "),
    }
}

/// One line naming the gates missing from the session, once a session for each set of them; empty when nothing is
/// missing or too few stops have run to judge. Counts the stop it is asked about.
pub fn warning(call: &Call) -> String {
    let session = field(call, "session_id");
    if session.is_empty() || set(call, "stop_hook_active") || is_gate_dry_run(&call.env) {
        return String::new();
    }
    let dir = session_dir(&call.env, session);
    if count_stop(&dir) < MIN_LIVE_STOPS {
        return String::new();
    }
    let gates = expected(call);
    if gates.is_empty() {
        return String::new();
    }
    let markers: HashSet<String> = fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
    let seen: Vec<String> = markers.iter().filter_map(|name| name.strip_prefix("tool.")).map(str::to_string).collect();
    let mut missing: Vec<String> = gates
        .iter()
        .filter(|gate| !markers.contains(&format!("run.{}.{}", gate.event, safe(&gate.script))) && (gate.event == "Stop" || covered(gate.matcher.as_deref(), &seen)))
        .map(|gate| gate.script.clone())
        .collect();
    missing.sort();
    missing.dedup();
    if missing.is_empty() {
        return String::new();
    }
    let key = missing.join(",");
    let warned = jspath::join(Style::native(), &[&dir, "warned"]);
    if fs::read_to_string(&warned).is_ok_and(|text| text.split('\n').any(|line| line == key)) || stop_rows(field(call, "transcript_path")) < MIN_STOPS {
        return String::new();
    }
    if Path::new(&dir).exists() {
        let _ = OpenOptions::new().append(true).create(true).open(&warned).and_then(|mut file| writeln!(file, "{key}"));
    }
    format!("Gates listed in hooks.json never ran in this session: {}. Its hook wiring predates them: restart this session to load them.", listed(&missing))
}
