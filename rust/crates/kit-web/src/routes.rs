//! Which part answers which address.

use kit_store::cache::select::select;
use serde_json::json;

use crate::projects::{self, Project};
use crate::reply::{Fault, Reply};
use crate::request::Request;
use crate::{detail, files, mentions, questions, tickets, waiting, writes, Web};

const SERVICE: &str = "claude-kit-web";

fn health(web: &Web) -> Reply {
    let is_level = select(&web.env(), "SELECT 1 AS one", &[]).is_ok();
    Reply::data(json!({ "status": "ok", "cacheFresh": is_level }), json!({}))
}

/// Who this server is: what a check needs to know that the one it expects answers.
fn resident(web: &Web) -> Reply {
    let root = &web.settings.kit_root;
    let sha = root.rsplit(['/', '\\']).next().unwrap_or_default();
    Reply::data(json!({ "service": SERVICE, "pid": std::process::id(), "root": root, "sha": sha, "startedAt": web.settings.started_at }), json!({}))
}

fn project(web: &Web, asked: &Request, key: &str, rest: &[&str]) -> Option<Result<Reply, Fault>> {
    let of = |act: &dyn Fn(&Project) -> Result<Reply, Fault>| Some(Project::of(&web.env(), key).and_then(|project| act(&project)));
    match (asked.method.as_str(), rest) {
        ("GET" | "HEAD", ["tickets"]) => of(&|project| tickets::list(&web.env(), project, asked)),
        ("GET" | "HEAD", ["tickets", id]) => of(&|project| detail::ticket(&web.env(), project, id, asked.asked("agent"))),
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

pub fn answer(web: &Web, asked: &Request) -> Result<Reply, Fault> {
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
