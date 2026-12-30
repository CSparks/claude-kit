//! A note, epic, request or question filed straight into its store (scripts/t-create.mjs). The words are checked before an id
//! is taken, so a refused call uses none up.

use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_store::tickets::md_body::stamp;

use crate::item_file::{read, write};
use crate::pattern::pattern;
use crate::reserve::reserve;
use crate::write_item::{write_new, New};
use crate::{config, thrown, usage, Done, Stop, Task};

const QUESTION: &str = "question";
const ANSWERERS: [&str; 2] = ["chris", "claude"];
const PRIORITY: &str = "medium";

/// The store of a kind of item, what the verb takes, and whether the item has a priority.
fn kind_of(verb: &str) -> (&'static str, &'static str, bool) {
    match verb {
        "epic" => ("epics", usage::EPIC, true),
        "request" => ("requests", usage::REQUEST, true),
        QUESTION => ("questions", usage::QUESTION, false),
        _ => ("notes", usage::NOTE, false),
    }
}

fn priority(task: &Task, verb: &str) -> Result<String, String> {
    let config = config::read(&task.ai());
    let own = || config.type_priority.get(verb).cloned().unwrap_or_else(|| PRIORITY.to_string());
    let priority = task.flags.text("priority").map_or_else(own, str::to_string);
    if config.priorities.contains(&priority) {
        return Ok(priority);
    }
    Err(format!("t {verb}: unknown priority '{priority}' (config.priorities: {})", config.priorities.join(", ")))
}

pub fn create(task: &mut Task, verb: &str) -> Done {
    let (store, usage, has_priority) = kind_of(verb);
    let title = task.words(0);
    if trim(&title).is_empty() {
        return Err(Stop::misused(usage));
    }
    let body = task.file_text()?.or_else(|| task.flags.text("body").map(str::to_string)).unwrap_or_default();
    if title.contains(['\n', '\r']) {
        return Err(thrown(format!("t {verb}: a title is a single line — put the detail in --body or --file")));
    }
    let priority = if has_priority { Some(priority(task, verb).map_err(thrown)?) } else { None };
    let answerer = task.flags.text("answerableBy").filter(|_| verb == QUESTION).map(str::to_string);
    if answerer.as_deref().is_some_and(|who| !ANSWERERS.contains(&who)) {
        return Err(thrown(format!("t question: --answerable-by is one of: {}", ANSWERERS.join(", "))));
    }

    let id = reserve(task.call, &task.root, store).map_err(thrown)?;
    let (title, body) = (trim(&title), trim(&body));
    let new = New { store, id: &id, kind: None, priority: priority.as_deref(), title, links: &task.flags.list("links"), text: if body.is_empty() { title } else { body } };
    let rel = write_new(task.call, &task.ai(), &new).map_err(thrown)?;
    let path = jspath::join(Style::native(), &[&task.ai(), &rel]);
    let mut text = read(&path).map_err(thrown)?.replacen("[<YYYY-MM-DD HH:MM>]", &format!("[{}]", stamp(task.call.now_ms)), 1);
    if let Some(who) = answerer {
        text = pattern!(r"(?m)^answerable_by:[^\r\n]*$").replace(&text, regex::NoExpand(&format!("answerable_by: {who}"))).into_owned();
    }
    write(task.call, &path, &text).map_err(thrown)?;
    task.refresh();
    let path = task.relative(&path);
    task.say(format!("{verb}: {id} -> {path}"));
    Ok(())
}
