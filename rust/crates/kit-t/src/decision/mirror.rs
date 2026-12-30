//! A decision of a game that settles a concern of the framework is an open ticket of the framework's own store the same turn
//! (scripts/framework-mirror.mjs), and says so in `promoted:`.

use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_base::paths::project_name;
use kit_store::dispatch::framework_scope::{consumes_framework, framework_ai_dir, is_framework_decision, is_framework_store};
use kit_store::questions::js::utf16_prefix;
use kit_store::tickets::frontmatter::{field, split_frontmatter};

use crate::item_file::{read, write};
use crate::reserve::Ids;
use crate::write_item::{write_new, New};
use crate::{config, Task};

const TICKETS: &str = "tickets";
/// The first of these the framework's settings know is the ticket's type.
const TYPES: [&str; 3] = ["task", "chore", "feature"];
const BODY_UNITS: usize = 1500;

fn ticket_type(ai: &str) -> String {
    let known = config::read(ai).classifications;
    let wanted = TYPES.iter().find(|kind| known.iter().any(|one| one == *kind)).map(|kind| (*kind).to_string());
    wanted.or_else(|| known.into_iter().next()).unwrap_or_else(|| TYPES[0].to_string())
}

/// The text with a line `key: value` of its frontmatter set, or added at the block's end.
fn with_field(text: &str, key: &str, value: &str) -> String {
    let line = format!("{key}: {value}");
    let held = kit_store::js::regex(&format!(r"(?m)^{key}:[^\n\r]*"));
    if held.is_match(text) {
        return held.replace(text, regex::NoExpand(&line)).into_owned();
    }
    crate::pattern::pattern!(r"\r?\n---").replace(text, regex::NoExpand(&format!("\n{line}\n---"))).into_owned()
}

/// Mirrors the decision at `path` and returns the ticket, `None` for one that is not the framework's to build.
pub fn mirror(task: &Task, path: &str) -> Result<Option<String>, String> {
    let ai = framework_ai_dir(&task.registry);
    let text = read(path)?;
    let Some(parts) = split_frontmatter(&text) else { return Ok(None) };
    let [id, title, summary, date, promoted] = ["id", "title", "summary", "date", "promoted"].map(|key| field(parts.fm, key));
    let is_ours = ai.is_empty() || id.is_empty() || !promoted.is_empty() || is_framework_store(&task.root, &task.registry, &task.call.env);
    if is_ours || !consumes_framework(&task.root, &task.call.kit_root) || !is_framework_decision(&title, &summary) {
        return Ok(None);
    }
    let ids = Ids::of(task.call, &ai, &ai, TICKETS);
    if ids.key.is_empty() {
        return Err(format!("no ids.key in {}", jspath::join(Style::native(), &[&ai, "config.yml"])));
    }
    let ticket = ids.next()?;
    let project = project_name(&task.root);
    let on = if date.is_empty() { String::new() } else { format!(" ({date})") };
    let summary = if summary.is_empty() { String::new() } else { format!("Summary: {summary}") };
    let body = format!(
        "Mirrored from the {project} decision {id}{on}: the maintainer ruled this a framework concern, so the framework store carries it as work (KIT-T943).\n{summary}\nDecision file: {path}\n\n{}\n\nBuild it in the framework, or record why not on this ticket; close it against the landing commit. The {project} decision points back here with promoted:.",
        utf16_prefix(trim(parts.rest), BODY_UNITS)
    );
    let new = New {
        store: TICKETS,
        id: &ticket,
        kind: Some(&ticket_type(&ai)),
        priority: Some("high"),
        title: &format!("Framework decision {id}: {title}"),
        links: std::slice::from_ref(&id),
        text: &body,
    };
    let file = jspath::join(Style::native(), &[&ai, &write_new(task.call, &ai, &new)?]);
    write(task.call, &file,&with_field(&with_field(&read(&file)?, "status", "todo"), "labels", "[framework-decision]"))?;
    write(task.call, path, &text.replacen('\n', &format!("\npromoted: {ticket}\n"), 1))?;
    Ok(Some(ticket))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_is_set_where_it_stands_or_added_to_the_block() {
        assert_eq!(with_field("---\nid: a\nstatus: open # x\n---\nstatus: b", "status", "todo"), "---\nid: a\nstatus: todo\n---\nstatus: b");
        assert_eq!(with_field("---\nid: a\n---\n\n---\n", "labels", "[$1]"), "---\nid: a\nlabels: [$1]\n---\n\n---\n");
    }
}
