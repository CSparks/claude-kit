//! Every comment of every project that calls someone with `@`, and the notes that they read it.

use std::sync::Arc;

use kit_base::jstext::is_space;
use kit_store::cache::commented_tickets;
use kit_store::comments::{acknowledged, parse_comments};
use kit_store::questions::js::{utf16_len, utf16_prefix};
use kit_t::page::acknowledge;
use serde_json::{json, Value};

use crate::projects::Project;
use crate::reply::{Fault, Reply};
use crate::request::{distinct, text, Request};
use crate::title::pattern;
use crate::Web;

const EXCERPT_UNITS: usize = 240;

/// The names a text calls, each once.
pub fn names(said: &str) -> Vec<String> {
    distinct(pattern!(r"@([\w-]+)").captures_iter(said).filter_map(|found| found.get(1)).map(|name| name.as_str()))
}

fn excerpt(said: &str) -> String {
    let line = said.split(is_space).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    if utf16_len(&line) > EXCERPT_UNITS { format!("{}…", utf16_prefix(&line, EXCERPT_UNITS - 1)) } else { line }
}

struct Mention {
    reference: String,
    at: String,
    is_unread: bool,
    value: Value,
}

/// Those of every project, unread first and then the newest, and one row for each project that could be read.
fn collected(web: &Web, agent: &str) -> (Vec<(usize, Mention)>, Arc<Vec<Project>>, Vec<Value>) {
    let env = web.env();
    let (mut found, mut rows) = (Vec::new(), Vec::new());
    let projects = web.projects();
    for (at, project) in projects.iter().enumerate() {
        // A project whose store the database does not hold leaves the others in the list.
        let Ok(tickets) = commented_tickets(&env, &project.key, &format!("@{agent}")) else { continue };
        let read = project.root.as_deref().map(|root| acknowledged(root, agent)).unwrap_or_default();
        let (name, before) = (project.display_name(), found.len());
        for (id, body) in tickets {
            for one in parse_comments(&body).into_iter().filter(|one| one.mentions(agent)) {
                let reference = format!("{id}#{}", one.ordinal);
                let is_unread = !read.contains(&reference);
                let value = json!({
                    "projectKey": project.key, "projectName": name, "writable": project.root.is_some(), "id": id, "ref": reference,
                    "ordinal": one.ordinal, "author": one.author, "ts": one.ts, "excerpt": excerpt(&one.text), "unread": is_unread,
                });
                found.push((at, Mention { reference, at: one.ts, is_unread, value }));
            }
        }
        let unread = found[before..].iter().filter(|(_, one)| one.is_unread).count();
        rows.push(json!({ "key": project.key, "name": name, "total": found.len() - before, "unread": unread }));
    }
    found.sort_by(|(_, a), (_, b)| b.is_unread.cmp(&a.is_unread).then_with(|| b.at.cmp(&a.at)));
    (found, projects, rows)
}

fn who(web: &Web, named: Option<String>) -> String {
    named.unwrap_or_else(|| web.viewer())
}

/// The mentions of the chosen projects; none chosen is all. The list of projects always names every one.
pub fn list(web: &Web, asked: &Request) -> Reply {
    let agent = who(web, distinct(asked.asked("agent").into_iter()).pop());
    let wanted = asked.all_asked("project");
    let (mut found, projects, rows) = collected(web, &agent);
    found.retain(|(at, _)| wanted.is_empty() || wanted.contains(&projects[*at].key));
    let unread = found.iter().filter(|(_, one)| one.is_unread).count();
    let mentions: Vec<Value> = found.into_iter().map(|(_, one)| one.value).collect();
    let count = mentions.len();
    Reply::data(json!({ "agent": agent, "unreadCount": unread, "mentions": mentions, "projects": rows }), json!({ "count": count, "unreadCount": unread }))
}

pub fn read_one(web: &Web, asked: &Request) -> Result<Reply, Fault> {
    let agent = who(web, asked.word("agent"));
    let reference = asked.word("ref").ok_or_else(|| Fault::request("ref is required (<id>#<ordinal>)"))?;
    let projects = web.projects();
    let project = Project::named_by(&projects, &asked.sent("projectKey").unwrap_or_default())?;
    let refusal = || Fault::new(409, "not_writable", format!("project '{}' has no local repo here — acks are not writable", project.key));
    let root = project.root.as_deref().ok_or_else(refusal)?;
    let (reference, already) = acknowledge(&web.call(&web.env()), root, &reference, &agent).map_err(|why| Fault::new(400, "ack_failed", why))?;
    Ok(Reply::written(json!({ "projectKey": project.key, "ref": reference, "agent": agent, "already": already })))
}

/// Every unread one of the chosen projects. Those that cannot be noted on this machine are counted as skipped.
pub fn read_all(web: &Web, asked: &Request) -> Reply {
    let agent = who(web, asked.word("agent"));
    let chosen = asked.body.get("project").map(|named| named.as_array().map_or_else(|| vec![text(named)], |all| all.iter().map(text).collect()));
    let chosen: Vec<String> = chosen.unwrap_or_default().into_iter().flatten().collect();
    let wanted = distinct(chosen.iter().map(String::as_str));
    let (found, projects, _) = collected(web, &agent);
    let (mut noted, mut skipped, call) = (0, 0, web.call(&web.env()));
    for (at, one) in found.iter().filter(|(at, one)| one.is_unread && (wanted.is_empty() || wanted.contains(&projects[*at].key))) {
        let done = projects[*at].root.as_deref().is_some_and(|root| acknowledge(&call, root, &one.reference, &agent).is_ok());
        if done { noted += 1 } else { skipped += 1 }
    }
    Reply::written(json!({ "agent": agent, "acked": noted, "skipped": skipped }))
}
