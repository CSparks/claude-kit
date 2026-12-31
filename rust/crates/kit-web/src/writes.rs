//! What the page changes: comments, status, criteria, new tickets and a project's name. Each goes through the code of the `t`
//! verbs, so its refusals stand here too; the page acts as an agent and cannot do what only the maintainer may.

use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_store::board;
use kit_store::store_writes::Changes;
use kit_store::comments::parse_comments;
use kit_store::js::regex;
use kit_store::questions::js::utf16_len;
use kit_store::registry::{read_registry, registry_path};
use kit_store::tickets::evidence::has_evidence;
use kit_t::page::{self, Said, Standing};
use serde_json::{json, Value};

use crate::detail::acting_agent;
use crate::projects::Project;
use crate::reply::{Fault, Reply};
use crate::request::{text, Request};
use crate::title::pattern;
use crate::Web;

const NAME_UNITS: usize = 48;

/// Brings the board and the database level, so the next read has the change, and has the store committed. A board that could
/// not be rebuilt does not undo the write.
fn after_write(web: &Web, root: &str, label: &str, changes: Changes) {
    if let Err(why) = board::rebuild(&web.env(), &web.settings.kit_root, root) {
        eprintln!("[web] the board of {root} was not rebuilt: {why}");
    }
    web.commits.want(&jspath::join(Style::native(), &[root, ".ai"]), label, changes.finish());
}

fn needed(asked: &Request, name: &str) -> Result<String, Fault> {
    asked.sent(name).filter(|sent| !trim(sent).is_empty()).ok_or_else(|| Fault::request(format!("{name} is required")))
}

pub fn comment(web: &Web, project: &Project, id: &str, asked: &Request) -> Result<Reply, Fault> {
    let root = project.writable()?;
    let changes = Changes::begin();
    let said = Said { author: asked.word("author").unwrap_or_else(|| web.viewer()), text: needed(asked, "text")? };
    let added = page::comment(&web.call(&web.env()), root, id, &said)?;
    after_write(web, root, &format!("comment {id}"), changes);
    Ok(Reply::made(json!({ "id": id, "ref": format!("{id}#{}", added.number), "ordinal": added.number, "mentions": added.mentions, "spilled": added.is_long })))
}

/// The page counts criteria from 0, as a ticket's answer lists them.
pub fn criterion(web: &Web, project: &Project, (id, at): (&str, &str), checked: bool, asked: &Request) -> Result<Reply, Fault> {
    let root = project.writable()?;
    let changes = Changes::begin();
    let at: usize = at.parse().map_err(|_| Fault::request("index must be a non-negative integer"))?;
    let text = page::set_criterion(&web.call(&web.env()), root, id, at, checked, asked.word("note").as_deref())?;
    after_write(web, root, &format!("tick {id}"), changes);
    Ok(Reply::written(json!({ "id": id, "index": at, "checked": checked, "criterion": text })))
}

pub fn new_criterion(web: &Web, project: &Project, id: &str, asked: &Request) -> Result<Reply, Fault> {
    let root = project.writable()?;
    let changes = Changes::begin();
    let text = page::add_criterion(&web.call(&web.env()), root, id, &needed(asked, "text")?)?;
    after_write(web, root, &format!("add criterion {id}"), changes);
    Ok(Reply::made(json!({ "id": id, "criterion": text })))
}

pub fn new_ticket(web: &Web, project: &Project, asked: &Request) -> Result<Reply, Fault> {
    let root = project.writable()?;
    let changes = Changes::begin();
    let (kind, title) = (needed(asked, "type")?, needed(asked, "title")?);
    let priority = asked.sent("priority").filter(|priority| !priority.is_empty());
    let description = asked.sent("description").unwrap_or_default();
    let (id, path) = page::new_ticket(&web.call(&web.env()), root, trim(&kind), &title, priority.as_deref(), &description)?;
    after_write(web, root, &format!("create {id}"), changes);
    let file = jspath::relative(Style::native(), root, &path).replace('\\', "/");
    Ok(Reply::made(json!({ "id": id, "file": file })))
}

/// Whether a move goes back in the order the project's tickets take.
fn is_back(flow: &[String], from: &str, to: &str) -> bool {
    let place = |state: &str| flow.iter().position(|known| known == state);
    place(from).zip(place(to)).is_some_and(|(from, to)| to < from)
}

/// The text with a call to whoever has to take the work up again: the last one who commented and is not the maintainer.
fn calling(web: &Web, ticket: &str, reason: &str) -> String {
    let viewer = web.viewer().to_lowercase();
    let last = parse_comments(ticket).into_iter().rev().find(|one| one.author.to_lowercase() != viewer);
    let name = last.map_or_else(|| acting_agent(&web.settings.env), |one| one.author);
    let is_called = regex(&format!(r"(?i)@{}(?-u:\b)", regex::escape(&name))).is_match(reason);
    if is_called { reason.to_string() } else { format!("@{name} {reason}") }
}

fn reason(body: &Value) -> String {
    let given = body.get("comment").map(|comment| comment.get("text").unwrap_or(comment));
    given.and_then(text).map(|given| trim(&given).to_string()).unwrap_or_default()
}

pub fn status(web: &Web, project: &Project, id: &str, asked: &Request) -> Result<Reply, Fault> {
    let root = project.writable()?;
    let changes = Changes::begin();
    let (state, reason) = (needed(asked, "status")?, reason(&asked.body));
    let who = asked.word("agent").unwrap_or_else(|| web.viewer());
    let judge = |ticket: &Standing| {
        let is_back = is_back(&ticket.flow, &ticket.status, &state);
        if is_back && reason.is_empty() {
            let why = format!("{id}: sending back ({} → {state}) requires a comment saying what needs to change", ticket.status);
            return Err(Fault::new(422, "send_back_needs_comment", why));
        }
        let closing = if ticket.uat == "required" { "review" } else { "done" };
        if state == closing && !has_evidence(&ticket.text) {
            let why = format!(
                "evidence floor: cannot move {id} to {state} without a test artifact (a test path, a suite-run reference, or a fixing commit) — or a [no-test: reason] note"
            );
            return Err(Fault::new(422, "evidence_floor", why));
        }
        let text = if is_back { calling(web, &ticket.text, &reason) } else { reason.clone() };
        Ok(Some(Said { author: who.clone(), text }).filter(|said| !said.text.is_empty()))
    };
    let env = web.env();
    let note = format!("status set via web API (agent: {who})");
    let moved = page::move_ticket(&web.call(&env), read_registry(&registry_path(&env)), root, (id, &state, &note), judge)?;
    after_write(web, root, &format!("status {id} → {state}"), changes);
    Ok(Reply::written(json!({ "id": id, "from": moved.from, "to": state, "archived": moved.is_archived, "warnings": moved.warnings })))
}

/// One line of the project's settings, replaced or added.
pub fn rename(web: &Web, project: &Project, asked: &Request) -> Result<Reply, Fault> {
    let name = asked.word("displayName").ok_or_else(|| Fault::request("displayName is required"))?;
    if utf16_len(&name) > NAME_UNITS {
        return Err(Fault::request(format!("displayName must be {NAME_UNITS} chars or fewer")));
    }
    if name.contains(['\n', '\r']) {
        return Err(Fault::request("displayName may not contain newlines"));
    }
    let path = project.settings();
    let text = kit_base::local_files::read_text(&path).map_err(|_| Fault::missing(format!("no config.yml for project '{}'", project.key)))?;
    let line = format!("display_name: \"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""));
    let held = pattern!(r"(?m)^[ \t]*display_name:[^\n\r]*").find(&text);
    let updated = held.map_or_else(
        || format!("{}\n\n# The project's name in the web page, set there; without it, a name is made from the folder's.\n{line}\n", text.trim_end_matches('\n')),
        |held| format!("{}{line}{}", &text[..held.start()], &text[held.end()..]),
    );
    if updated == text {
        return Ok(Reply::written(json!({ "key": project.key, "displayName": name })));
    }
    std::fs::write(&path, updated).map_err(|why| Fault::from(why.to_string()))?;
    web.commits.want(&project.ai_dir, &format!("rename {}", project.key), vec![path]);
    Ok(Reply::written(json!({ "key": project.key, "displayName": name })))
}
