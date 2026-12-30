//! One ticket whole: its fields, its sections, its history and its comments.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use kit_base::iso_time::iso_string;
use kit_base::jstext::trim;
use kit_base::Env;
use kit_store::comments::{acknowledged, parse_comments};
use kit_store::git_state::remote_web_url;
use kit_store::tickets::md_body::section_range;
use kit_t::page::criteria_of;
use serde_json::{json, Value};

use crate::mentions::names;
use crate::projects::Project;
use crate::reply::{Fault, Reply};
use crate::tickets::{body, or_null, rows, text};
use crate::title::shown;
use crate::{now_ms, Web};

const TICKET: &str = "SELECT id, scope, type, status, priority, title, parent, milestone, archived, fts_rowid FROM items WHERE id = ?1 AND scope = ?2";
const HISTORY: &str = "SELECT ts, event, detail FROM history WHERE item_id = ?1 ORDER BY ts";
const LINKS: &str = "SELECT rel, to_id AS \"to\" FROM links WHERE from_id = ?1";
const AGENT: &str = "claude";
const REMOTE_TIME: Duration = Duration::from_secs(10 * 60);

/// Who a session acts as when nobody is named.
pub fn acting_agent(env: &Env) -> String {
    let named = env.non_empty("KIT_AGENT").or_else(|| env.non_empty("CLAUDE_AGENT")).map(trim).unwrap_or_default();
    if named.is_empty() { AGENT.to_string() } else { named.to_string() }
}

fn section(body: &str, heading: &str) -> String {
    let lines: Vec<&str> = body.split('\n').collect();
    section_range(&lines, heading).map_or_else(String::new, |(start, end)| trim(&lines[start..end].join("\n")).to_string())
}

fn comments(id: &str, body: &str, root: Option<&str>, agent: &str) -> Vec<Value> {
    let read = root.map(|root| acknowledged(root, agent)).unwrap_or_default();
    let shape = |one: kit_store::comments::Comment| {
        let reference = format!("{id}#{}", one.ordinal);
        let calls_agent = one.mentions(agent);
        let is_unread = calls_agent && !read.contains(&reference);
        json!({
            "ref": reference, "ordinal": one.ordinal, "ts": one.ts, "author": one.author, "text": one.text, "mentions": names(&one.text),
            "mentionsAgent": calls_agent, "unread": is_unread,
        })
    };
    parse_comments(body).into_iter().map(shape).collect()
}

/// The web address of each repository. Asking for one starts git, so an answer is held for a while.
#[derive(Default)]
pub struct Remotes(Mutex<HashMap<String, (Instant, Option<String>)>>);

impl Remotes {
    fn of(&self, root: &str, env: &Env) -> Option<String> {
        let held = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, address)) = held().get(root).filter(|(since, _)| since.elapsed() < REMOTE_TIME) {
            return address.clone();
        }
        let address = remote_web_url(root, env);
        held().insert(root.to_string(), (Instant::now(), address.clone()));
        address
    }
}

pub fn ticket(web: &Web, project: &Project, id: &str, agent: Option<&str>) -> Result<Reply, Fault> {
    let env = &web.env();
    // Taken before the read: `scripts/md-cache.mjs` compares it with the time of a write to see whether the answer holds it.
    let read_at = iso_string(now_ms());
    let missing = || Fault::missing(format!("unknown ticket '{id}' in project '{}'", project.key));
    let row = rows(env, TICKET, &[id, &project.key])?.into_iter().next().ok_or_else(missing)?;
    let body = body(env, &row)?;
    let agent = agent.map_or_else(|| acting_agent(env), str::to_string);
    let criteria: Vec<Value> =
        criteria_of(&body).into_iter().enumerate().map(|(at, one)| json!({ "index": at, "text": one.text, "checked": one.is_checked })).collect();
    let all = |sql: &str| rows(env, sql, &[id]).map(|rows| rows.into_iter().map(Value::Object).collect::<Vec<_>>());
    let data = json!({
        "id": row["id"], "scope": row["scope"], "type": row["type"], "status": row["status"], "priority": row["priority"],
        "title": shown(text(&row, "title"), &body), "milestone": or_null(&row, "milestone"), "parent": or_null(&row, "parent"),
        "archived": row["archived"].as_i64().is_some_and(|archived| archived != 0),
        "remoteUrl": project.root.as_deref().and_then(|root| web.remotes.of(root, env)),
        "links": all(LINKS)?, "description": section(&body, "Description"), "acceptanceCriteria": criteria, "notes": section(&body, "Notes"),
        "history": all(HISTORY)?, "comments": comments(id, &body, project.root.as_deref(), &agent),
    });
    Ok(Reply::data(data, json!({ "cached": true, "cachedAt": read_at })))
}
