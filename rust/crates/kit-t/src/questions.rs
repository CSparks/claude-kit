//! `t ask` and `t resolve`: a question of the store is asked in a session, and then answered (scripts/t/ask.mjs,
//! scripts/question-asks.mjs).

use kit_base::identity::resolve_user;
use kit_base::jspath;
use kit_base::jstext::{is_space, trim};
use kit_store::session_identity::read_identity;
use kit_store::tickets::frontmatter::{field, set_field, split_frontmatter};
use kit_store::tickets::md_body::{append_under_section, stamp};

use crate::item_file::{read, write};
use crate::pattern::pattern;
use crate::{thrown, usage, Done, Stop, Task};

const FOLDER: &str = "/questions/";
const OPEN: [&str; 3] = ["open", "todo", "doing"];
const SESSION_ENVS: [&str; 2] = ["CLAUDE_SESSION_ID", "CLAUDE_CODE_SESSION_ID"];
const DAY_LETTERS: usize = 10;

/// The file of the question `id`.
fn file_of(task: &Task, id: &str) -> Result<String, Stop> {
    let file = task.item_path(id).filter(|file| jspath::slashed(file).contains(FOLDER));
    file.ok_or_else(|| thrown(format!("{id}: no question file (t ask / t resolve take <KEY>-Q### ids)")))
}

/// The session a question is asked in: the one named, the caller's own, or the one the store last heard of.
fn session_of(task: &Task) -> Result<String, Stop> {
    let named = task.flags.text("session").or_else(|| SESSION_ENVS.iter().find_map(|name| task.call.env.non_empty(name)));
    let session = named.map_or_else(|| read_identity(&task.ai()).session, str::to_string);
    if session.is_empty() { Err(thrown("no session id found — pass --session <name>")) } else { Ok(session) }
}

pub fn ask(task: &mut Task) -> Done {
    let id = task.word(0).to_string();
    if id.is_empty() {
        return Err(Stop::misused(usage::ASK));
    }
    let file = file_of(task, &id)?;
    let session = session_of(task)?;
    let line = format!("- [{}] (asked) {session}", stamp(task.call.now_ms));
    let text = append_under_section(&read(&file).map_err(thrown)?, "History", &line);
    write(task.call, &file, &text).map_err(thrown)?;
    task.refresh();
    task.say(format!("ask: {id} asked by {session}"));
    Ok(())
}

/// The body with the answer in the place of its resolution line, or after its opening text when it has none.
fn with_resolution(body: &str, line: &str) -> String {
    if let Some(held) = pattern!(r"(?m)^\*\*Resolution:\*\*.*$").find(body) {
        return format!("{}{line}{}", &body[..held.start()], &body[held.end()..]);
    }
    let trimmed = |text: &str| text.trim_end_matches(is_space).to_string();
    match pattern!(r"\n## |<!--").find(body) {
        Some(end) => format!("{}\n\n{line}\n{}", trimmed(&body[..end.start()]), &body[end.start()..]),
        None => format!("{}\n\n{line}\n", trimmed(body)),
    }
}

pub fn resolve(task: &mut Task) -> Done {
    let (id, answer) = (task.word(0).to_string(), task.words(1));
    if id.is_empty() || trim(&answer).is_empty() {
        return Err(Stop::misused(usage::ASK));
    }
    let file = file_of(task, &id)?;
    let text = read(&file).map_err(thrown)?;
    let Some(parts) = split_frontmatter(&text).filter(|parts| OPEN.contains(&field(parts.fm, "status").as_str())) else {
        return Err(thrown(format!("{id}: already resolved")));
    };
    let who = task.flags.text("by").map_or_else(|| resolve_user(&task.call.env, task.registry.user.as_str()), str::to_string);
    let at = stamp(task.call.now_ms);
    let body = with_resolution(parts.rest, &format!("**Resolution:** ({}, {who}) {answer}", &at[..DAY_LETTERS]));
    let body = append_under_section(&body, "History", &format!("- [{at}] (resolved) {who}"));
    let text = format!("{}{}{}{body}", parts.open, set_field(parts.fm, "status", "resolved"), parts.close);
    write(task.call, &file, &text).map_err(thrown)?;
    task.refresh();
    task.say(format!("resolve: {id} resolved by {who}"));
    Ok(())
}
