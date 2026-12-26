//! Two measurements of this machine, run by name with `--ignored --nocapture`. Both only read, and print counts and first
//! words, never a command.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hook_core::testing::{TempDir, TestCall};
use hook_core::Call;
use hook_parity::transcripts_root;
use kit_base::{Clock, Env};
use serde_json::{json, Value};
use tree_changes::leads::{kind_of, Kind, Place};

const LEADS_SHOWN: usize = 40;
const REPLAY_TIME: Duration = Duration::from_secs(120);
const RUNS: usize = 9;

fn logs(dir: &Path, found: &mut Vec<PathBuf>) {
    for path in fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            logs(&path, found);
        } else if path.extension().is_some_and(|ending| ending == "jsonl") {
            found.push(path);
        }
    }
}

/// Every shell call of the transcripts, newest first, through the first-word list. Each call counts once, by its id.
#[test]
#[ignore = "reads this machine's transcripts"]
fn how_many_calls_would_be_compared() {
    let kit = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    let kit = kit_base::jspath::realpath(kit).unwrap();
    let mut files = Vec::new();
    logs(&transcripts_root(&Env::from_process()), &mut files);
    files.sort_by_key(|file| std::cmp::Reverse(fs::metadata(file).and_then(|meta| meta.modified()).ok()));
    let started = Instant::now();
    let (mut seen, mut kinds, mut leads) = (HashSet::new(), HashMap::new(), HashMap::new());
    let (mut read, mut slowest) = (0, Duration::ZERO);
    for file in &files {
        if started.elapsed() > REPLAY_TIME {
            break;
        }
        read += 1;
        for line in BufReader::new(fs::File::open(file).unwrap()).lines().map_while(Result::ok).filter(|line| line.contains("\"tool_use\"")) {
            let Ok(row) = serde_json::from_str::<Value>(&line) else { continue };
            for part in row["message"]["content"].as_array().into_iter().flatten() {
                let (Some(tool), Some(command)) = (part["name"].as_str(), part["input"]["command"].as_str()) else { continue };
                if !matches!(tool, "Bash" | "PowerShell") || !seen.insert(part["id"].to_string()) {
                    continue;
                }
                let at = Instant::now();
                let home = Env::from_process().home_dir();
                let (kind, lead) = kind_of(command, tool == "PowerShell", Place { dir: row["cwd"].as_str().unwrap_or(&kit), kit_root: &kit, home: &home });
                slowest = slowest.max(at.elapsed());
                *kinds.entry(kind).or_insert(0) += 1;
                // A word that is no plain name may be text of someone's.
                let plain = lead.bytes().all(|b| b.is_ascii_alphanumeric() || b" ->_.".contains(&b)) && lead.len() < 24;
                *leads.entry((kind, if plain { lead } else { "(other)".to_string() })).or_insert(0) += 1;
            }
        }
    }
    println!("{} calls in {read} of {} transcripts; the slowest took {slowest:?}", seen.len(), files.len());
    for kind in [Kind::Reader, Kind::Builder, Kind::Rewriter, Kind::Unlisted] {
        let count: usize = kinds.get(&kind).copied().unwrap_or(0);
        println!("{kind:?}: {count} ({:.1}%)", 100.0 * count as f64 / seen.len() as f64);
        let mut own: Vec<(&String, &usize)> = leads.iter().filter(|((of, _), _)| *of == kind && kind != Kind::Reader).map(|((_, lead), n)| (lead, n)).collect();
        own.sort_by_key(|(lead, n)| (std::cmp::Reverse(**n), *lead));
        println!("  {}", own.iter().take(LEADS_SHOWN).map(|(lead, n)| format!("{lead} {n}")).collect::<Vec<_>>().join(", "));
    }
}

fn call(dir: &str, state: &TempDir, event: &str, id: usize, command: &str) -> Call {
    let payload = json!({ "hook_event_name": event, "session_id": "cost", "tool_use_id": format!("{command}{id}"), "tool_name": "Bash", "tool_input": { "command": command } });
    let mut call = TestCall::new(payload).cwd(dir).now_ms(Clock::system().now_ms).build();
    call.env = Env::from_process().for_event();
    call.env.set("CLAUDE_KIT_TURN_STATE", &state.path("state"));
    call
}

/// Time and program starts of one call in this checkout, before and after it. The turn state is a scratch folder.
#[test]
#[ignore = "times this checkout"]
fn what_a_call_costs_here() {
    let dir = std::env::var("MEASURED_REPO").unwrap_or_else(|_| kit_base::jspath::realpath(concat!(env!("CARGO_MANIFEST_DIR"), "/../../..")).unwrap());
    let state = TempDir::new("cost");
    for command in ["git status", "cargo test", "git checkout x", "node x.js"] {
        let mut rows = [Vec::new(), Vec::new()];
        let mut starts = [0, 0];
        let mut changed = 0;
        for id in 0..RUNS {
            for (at, event) in ["PreToolUse", "PostToolUse"].into_iter().enumerate() {
                let call = call(&dir, &state, event, id, command);
                let started = Instant::now();
                if at == 0 {
                    tree_changes::before(&call);
                } else if let Some(changes) = tree_changes::after(&call).unwrap() {
                    changed += changes.written.len() + changes.gone.len();
                }
                rows[at].push(started.elapsed().as_secs_f64() * 1e3);
                starts[at] = starts[at].max(call.env.starts() + call.env.shared_starts());
            }
        }
        rows.iter_mut().for_each(|row| row.sort_by(f64::total_cmp));
        let show = |at: usize| format!("{:.1} ms median, {:.1} most, {} starts", rows[at][RUNS / 2], rows[at][RUNS - 1], starts[at]);
        println!("{command}: before {}; after {}; {changed} files seen changed", show(0), show(1));
    }
}
