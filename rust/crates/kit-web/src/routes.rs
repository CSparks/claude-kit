//! Which part answers which address.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use kit_store::cache::select::select;
use serde_json::json;

use crate::projects::{self, Project};
use crate::reply::{Fault, Reply};
use crate::request::Request;
use crate::{detail, files, mentions, questions, tickets, waiting, writes, Web};

const SERVICE: &str = "claude-kit-web";
/// Written with the first whole read of the stores.
const FILLED: &str = "SELECT value FROM meta WHERE key = 'hydrated_at'";
/// The addresses whose answers come from the database.
const FROM_DATABASE: [&str; 3] = ["mentions", "projects", "waiting"];
/// The answers that read files in the folder of every project.
const FROM_EVERY_PROJECT: [&str; 4] = ["mentions", "projects", "questions", "waiting"];

fn health(web: &Web) -> Reply {
    Reply::data(json!({ "status": "ok", "cacheFresh": filled(web).is_ok() }), json!({}))
}

/// Refuses until the database has read the stores once: before that it answers every question with nothing.
fn filled(web: &Web) -> Result<(), Fault> {
    if web.is_filled.load(Ordering::Relaxed) {
        return Ok(());
    }
    if select(&web.env(), FILLED, &[]).map_err(Fault::unread)?.is_empty() {
        return Err(Fault::unread("it has not read the stores yet"));
    }
    web.is_filled.store(true, Ordering::Relaxed);
    Ok(())
}

/// Who this server is: what a check needs to know that the one it expects answers.
fn resident(web: &Web) -> Reply {
    let root = &web.settings.kit_root;
    let sha = root.rsplit(['/', '\\']).next().unwrap_or_default();
    Reply::data(json!({ "service": SERVICE, "pid": std::process::id(), "root": root, "sha": sha, "startedAt": web.settings.started_at }), json!({}))
}

fn project(web: &Web, asked: &Request, key: &str, rest: &[&str]) -> Option<Result<Reply, Fault>> {
    let of = |act: &dyn Fn(&Project) -> Result<Reply, Fault>| Some(Project::named_by(&web.projects(), key).and_then(act));
    match (asked.method.as_str(), rest) {
        ("GET" | "HEAD", ["tickets"]) => of(&|project| tickets::list(&web.env(), project, asked)),
        ("GET" | "HEAD", ["tickets", id]) => of(&|project| detail::ticket(web, project, id, asked.asked("agent"))),
        ("GET" | "HEAD", [store @ ("questions" | "decisions" | "inbox" | "notes")]) => of(&|project| tickets::others(&web.env(), project, store)),
        ("PATCH", []) => of(&|project| writes::rename(web, project, asked)),
        ("POST", ["tickets"]) => of(&|project| writes::new_ticket(web, project, asked)),
        ("POST", ["tickets", id, "comments"]) => of(&|project| writes::comment(web, project, id, asked)),
        ("POST", ["tickets", id, "status"]) => of(&|project| writes::status(web, project, id, asked)),
        ("POST", ["tickets", id, "criteria"]) => of(&|project| writes::new_criterion(web, project, id, asked)),
        ("POST", ["tickets", id, "criteria", at, act @ ("tick" | "untick")]) => {
            of(&|project| writes::criterion(web, project, (id, at), *act == "tick", asked))
        }
        _ => None,
    }
}

fn api(web: &Web, asked: &Request, parts: &[&str]) -> Option<Result<Reply, Fault>> {
    if parts.first().is_some_and(|part| FROM_DATABASE.contains(part)) {
        if let Err(fault) = filled(web) {
            return Some(Err(fault));
        }
    }
    match (asked.method.as_str(), parts) {
        ("GET" | "HEAD", ["resident"]) => Some(Ok(resident(web))),
        ("GET" | "HEAD", ["me"]) => Some(Ok(Reply::data(json!({ "alias": web.viewer() }), json!({})))),
        ("GET" | "HEAD", ["questions"]) => Some(questions::list(web, asked)),
        ("GET" | "HEAD", ["questions", "counts"]) => Some(Ok(questions::counts(web))),
        ("POST", ["questions", "seen"]) => Some(questions::seen(web, asked)),
        ("GET" | "HEAD", ["mentions"]) => Some(Ok(mentions::list(web, asked))),
        ("POST", ["mentions", "ack"]) => Some(mentions::read_one(web, asked)),
        ("POST", ["mentions", "ack-all"]) => Some(Ok(mentions::read_all(web, asked))),
        ("GET" | "HEAD", ["waiting"]) => Some(waiting::board(web)),
        ("GET" | "HEAD", ["projects"]) => Some(projects::list(web)),
        (_, ["projects", key, rest @ ..]) => project(web, asked, key, rest),
        _ => None,
    }
}

/// The answer to one request, `address` being its path and query as sent.
pub fn answer(web: &Arc<Web>, address: &str, asked: Request) -> Result<Reply, Fault> {
    let reads_every_project = asked.is_read && matches!(&asked.parts[..], [api, what] if api == "api" && FROM_EVERY_PROJECT.contains(&what.as_str()));
    if !reads_every_project {
        let answer = found(web, &asked);
        if !asked.is_read {
            web.projects.outdate();
            web.answers.outdate();
        }
        return answer;
    }
    let (own, asked) = (Arc::clone(web), Arc::new(asked));
    web.answers.get(address, move || found(&own, &asked))
}

fn found(web: &Web, asked: &Request) -> Result<Reply, Fault> {
    let parts: Vec<&str> = asked.parts.iter().map(String::as_str).collect();
    let answered = match parts.as_slice() {
        ["health"] if asked.is_read => Some(Ok(health(web))),
        ["api", rest @ ..] => api(web, asked, rest),
        ["health", ..] => None,
        _ if asked.is_read => files::file(web.settings.page.as_deref(), &asked.parts).map(Ok),
        _ => None,
    };
    answered.unwrap_or_else(|| Err(Fault::missing(format!("no route for {} {}", asked.method, asked.path))))
}
