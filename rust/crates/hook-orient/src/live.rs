//! Every live agent on the machine, across sessions and projects (hooks/lib/live-agents.mjs), from the harness's own
//! transcript and meta files. There are many of them, so they are read off the start's path.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::time::UNIX_EPOCH;

use kit_base::excluded_trees::excluded_roots;
use kit_base::jspath::{self, Style};
use kit_background_facts::{Kind, Run};
use kit_store::dispatch::dispatch_job::{job_families, model_override};
use kit_store::dispatch::dispatch_outcomes::family_of;
use kit_store::frameworks::agent_outcome::declared_job;
use kit_store::questions::agent_format::MODEL_UNKNOWN;
use kit_store::questions::orphan_shells::project_slug;
use kit_store::registry::{project_ai_dirs, read_registry, registry_path};
use kit_store::tickets::agent_roster::{partition_agents, read_agents, AGENT_ROSTER_TAIL};
use kit_store::tickets::dispatch_ladder::{ladder_root, read_ladder, Ladder};
use kit_store::tickets::model_tag::model_display;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::facts::pending;
use crate::{later, Ctx};

const LIVE: Kind = Kind { name: "orient-live-agents", stale_after_ms: 60_000, limit_ms: 30_000 };
const LIVE_IDLE_MIN: i64 = 90;
const PROMPT_BYTES: u64 = 4096;
const TASK_CLIP: usize = 40;
const MAX_LINES: usize = 8;
const ROSTER_TAIL_LINES: usize = 4000;
const TERMINAL: [&str; 6] = ["done", "error", "collected", "merged", "killed", "stale"];
const MS_PER_MIN: i64 = 60_000;
const ID_SHOWN: usize = 8;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Agent {
    pub id: String,
    pub project: String,
    pub kind: String,
    pub model: String,
    pub job: String,
    /// The families the job's table row allows, joined by "|".
    pub row: String,
    pub idle_min: i64,
    pub description: String,
    pub excluded: bool,
    pub flags: Vec<String>,
}

/// Ids a project's roster already marks finished; the latest row of an id decides.
fn terminal_ids(ai_dirs: &[(String, String)]) -> HashSet<String> {
    let mut done = HashSet::new();
    for (_, dir) in ai_dirs {
        let Ok(bytes) = fs::read(join(&[dir, "agents.jsonl"])) else { continue };
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<&str> = text.split('\n').filter(|l| !l.is_empty()).collect();
        let mut latest: HashMap<String, String> = HashMap::new();
        for line in &lines[lines.len().saturating_sub(ROSTER_TAIL_LINES)..] {
            let Ok(row) = serde_json::from_str::<Value>(line) else { continue };
            let text = |key: &str| row.get(key).and_then(Value::as_str).unwrap_or("").to_string();
            if !text("id").is_empty() {
                latest.insert(text("id"), text("status"));
            }
        }
        done.extend(latest.into_iter().filter(|(_, status)| TERMINAL.contains(&status.as_str())).map(|(id, _)| id));
    }
    done
}

/// The head of a transcript, where the brief's tokens stand.
fn brief_of(transcript: &str) -> String {
    let mut head = Vec::new();
    if let Ok(file) = fs::File::open(transcript) {
        // A read that fails part way leaves what was read.
        let _ = file.take(PROMPT_BYTES).read_to_end(&mut head);
    }
    String::from_utf8_lossy(&head).into_owned()
}

fn flags(model: &str, job: &str, brief: &str, ladder: &Ladder, excluded: bool) -> Vec<String> {
    let mut flags = Vec::new();
    if model.is_empty() {
        flags.push("no model".to_string());
    }
    if excluded {
        return flags;
    }
    match ladder.jobs.get(job).and_then(Value::as_object) {
        _ if job.is_empty() => flags.push("no job".to_string()),
        None => flags.push(format!("job '{job}' is not in the capability table")),
        Some(row) if !model.is_empty() && model_override(brief).is_empty() => {
            let allowed = job_families(row);
            if !allowed.contains(&family_of(model)) {
                flags.push(format!("model {} is not in the table row for {job} ({})", family_of(model), allowed.join("|")));
            }
        }
        Some(_) => {}
    }
    flags
}

fn folders(dir: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// The live agents: a transcript written in the last 90 minutes that no roster marks finished. Least idle first.
fn census(run: &Run, kit_root: &str) -> Vec<Agent> {
    let env = &run.env;
    let claude = env.non_empty("CLAUDE_HOME").map_or_else(|| join(&[&env.home_dir(), ".claude"]), str::to_string);
    let ladder = read_ladder(kit_root, ladder_root(env, kit_root), env).unwrap_or_default();
    let registry_file = registry_path(env);
    let raw: Value = fs::read(&registry_file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let excluded_slugs: Vec<String> =
        excluded_roots(&raw).iter().map(|r| r.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect()).collect();
    let done = terminal_ids(&project_ai_dirs(&read_registry(&registry_file)));
    let mut out = Vec::new();
    let projects = join(&[&claude, "projects"]);
    for project in folders(&projects) {
        for session in folders(&join(&[&projects, &project])) {
            let dir = join(&[&projects, &project, &session, "subagents"]);
            for name in folders(&dir) {
                let Some(id) = name.strip_prefix("agent-").and_then(|n| n.strip_suffix(".meta.json")) else { continue };
                if id.is_empty() || done.contains(id) {
                    continue;
                }
                let transcript = join(&[&dir, &format!("agent-{id}.jsonl")]);
                let written = fs::metadata(&transcript).and_then(|m| m.modified()).ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok());
                let Some(written) = written else { continue };
                let idle_min = (run.now_ms - written.as_millis() as i64).div_euclid(MS_PER_MIN);
                if idle_min > LIVE_IDLE_MIN {
                    continue;
                }
                let meta: Value = fs::read(join(&[&dir, &name])).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
                let text = |key: &str| meta.get(key).and_then(Value::as_str).unwrap_or("").to_string();
                let brief = brief_of(&transcript);
                let excluded = excluded_slugs.iter().any(|slug| project.starts_with(slug));
                let job = declared_job(&brief);
                let model = text("model").trim().to_string();
                let row = ladder.jobs.get(&job).and_then(Value::as_object).map(|r| job_families(r).join("|")).unwrap_or_default();
                let kind = if text("agentType").is_empty() { "?".to_string() } else { text("agentType") };
                let flags = flags(&model, &job, &brief, &ladder, excluded);
                out.push(Agent { id: id.to_string(), project: project.clone(), kind, model, job, row, idle_min, description: text("description"), excluded, flags });
            }
        }
    }
    out.sort_by_key(|a| a.idle_min);
    out
}

/// `C--Users-<name>-<name>-` in front of a project folder says nothing.
fn short_project(project: &str) -> &str {
    let Some(rest) = project.strip_prefix("C--Users-") else { return project };
    let mut parts = rest.splitn(3, '-');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(a), Some(b), Some(left)) if !a.is_empty() && !b.is_empty() => left,
        _ => project,
    }
}

/// A header and one line per agent, the flagged ones first.
pub fn agent_lines(list: &[&Agent], ladder: Option<&Ladder>) -> Vec<String> {
    if list.is_empty() {
        return Vec::new();
    }
    let line = |a: &&Agent| {
        let tag = if a.model.is_empty() { MODEL_UNKNOWN.to_string() } else { format!("[{}]", model_display(&a.model, ladder)) };
        let job = if a.excluded {
            "kit OFF (excluded tree)".to_string()
        } else if a.job.is_empty() {
            "job=?".to_string()
        } else if a.row.is_empty() {
            format!("job={}", a.job)
        } else {
            format!("job={} (table: {})", a.job, a.row)
        };
        let description = crate::clip(&a.description, TASK_CLIP);
        let flag = if a.flags.is_empty() { String::new() } else { format!("  !! {}", a.flags.join("; ")) };
        let id: String = a.id.chars().take(ID_SHOWN).collect();
        format!("  {tag} {}  {id}  {}  idle {}m  {job}  {description}{flag}", a.kind, short_project(&a.project), a.idle_min)
    };
    let (flagged, clean): (Vec<&&Agent>, Vec<&&Agent>) = list.iter().partition(|a| !a.flags.is_empty());
    let off = list.iter().filter(|a| a.excluded).count();
    let off = if off > 0 { format!(", {off} kit OFF") } else { String::new() };
    let bad = if flagged.is_empty() { ", none flagged".to_string() } else { format!(", {} flagged !!", flagged.len()) };
    let mut out = vec![format!("--- LIVE agents on this machine, all sessions ({}{off}{bad}) ---", list.len())];
    out.extend(flagged.into_iter().chain(clean).take(MAX_LINES).map(line));
    if list.len() > MAX_LINES {
        out.push(format!("  ... {} more", list.len() - MAX_LINES));
    }
    out
}

/// The agents of a census that is `age_ms` old, each idle for that much longer, without the ones past the limit.
pub fn still_live(mut agents: Vec<Agent>, age_ms: i64) -> Vec<Agent> {
    agents.iter_mut().for_each(|a| a.idle_min += age_ms.max(0) / MS_PER_MIN);
    agents.retain(|a| a.idle_min <= LIVE_IDLE_MIN);
    agents
}

pub fn section(ctx: &mut Ctx) {
    let (kit_root, now) = (ctx.call.kit_root.clone(), ctx.call.clock.now_ms);
    let known = ctx.facts.ask(&LIVE, "", &ctx.call.env, now, move |run| serde_json::to_string(&census(run, &kit_root)).ok());
    let slug = project_slug(&ctx.root);
    let here = slug.clone();
    later::follow(ctx, &LIVE, "", known.as_ref(), move |told, now| later::new_agents(&here, told, now));
    let found = known.and_then(|k| Some((serde_json::from_str::<Vec<Agent>>(&k.value).ok()?, now - k.at_ms, k.checked(now))));
    let Some((agents, age_ms, checked)) = found else {
        ctx.out.push(pending("LIVE agents of other sessions"));
        return;
    };
    let agents = still_live(agents, age_ms);
    let (env, kit_root) = (&ctx.call.env, &ctx.call.kit_root);
    let ladder = read_ladder(kit_root, ladder_root(env, kit_root), env).ok();
    let all: Vec<&Agent> = agents.iter().collect();
    let lines = agent_lines(&all, ladder.as_ref());
    if let Some((header, rows)) = lines.split_first() {
        ctx.block(&format!("{} ({checked}) ---", header.trim_end_matches(" ---")), rows.to_vec());
    }
    // This project's live agents with no roster row: a synchronous dispatch is recorded only when its result lands.
    let recorded: HashSet<String> = partition_agents(read_agents(&ctx.root, AGENT_ROSTER_TAIL, None), now)
        .in_flight
        .iter()
        .filter_map(|row| row.get("id").and_then(Value::as_str).map(str::to_string))
        .collect();
    let own: Vec<&Agent> = agents.iter().filter(|a| a.project == slug && !recorded.contains(&a.id)).collect();
    let lines = agent_lines(&own, ladder.as_ref());
    if let Some((_, rows)) = lines.split_first() {
        ctx.block(&format!("--- In-flight agents: live in this project, no dispatch row ({checked}) ---"), rows.to_vec());
    }
}
