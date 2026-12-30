//! Prose of any item: a paragraph added to its Notes (scripts/t-notes.mjs), or one section replaced by a file
//! (scripts/t-edit.mjs). Everything else in the item stays as it is.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::jstext::{is_space, trim};
use kit_store::tickets::frontmatter::split_frontmatter;
use kit_store::tickets::id_utils::file_for_id;
use kit_store::tickets::md_body::{append_paragraph, append_under_section, replace_section, split_history, stamp};

use crate::decision::rejected_answer_problem;
use crate::item_file::{read, write};
use crate::pattern::pattern;
use crate::{thrown, usage, Done, Stop, Task};

const SECTIONS: [&str; 4] = ["Description", "Plan", "Notes", "Body"];
/// Everything between the frontmatter and the History.
const BODY: &str = "Body";

/// Rewrites what follows the frontmatter of the item `id`, and returns its path.
fn rewrite(task: &Task, verb: &str, id: &str, change: impl FnOnce(&str) -> Result<String, String>) -> Result<String, String> {
    let ai = task.ai();
    let rel = file_for_id(Path::new(&ai), id).map_err(|why| why.to_string())?;
    if rel.is_empty() {
        return Err(format!("t {verb}: unknown id '{id}' — no item in {ai} carries it"));
    }
    let path = jspath::join(Style::native(), &[&ai, &rel]);
    let text = read(&path)?;
    let parts = split_frontmatter(&text).ok_or_else(|| format!("t {verb}: {id} has no frontmatter block"))?;
    write(task.call, &path, &format!("{}{}{}{}", parts.open, parts.fm, parts.close, change(parts.rest)?))?;
    Ok(path)
}

fn with_notes(rest: &str, text: &str) -> String {
    let prose = text.trim_end_matches(is_space);
    let history = pattern!(r"(?m)^## History\s*$").find(rest).filter(|_| !pattern!(r"(?m)^## Notes\s*$").is_match(rest));
    match history {
        Some(found) => format!("{}## Notes\n{prose}\n\n{}", &rest[..found.start()], &rest[found.start()..]),
        None => append_paragraph(rest, "Notes", prose),
    }
}

pub fn notes(task: &mut Task) -> Done {
    let id = task.word(0).to_string();
    if id.is_empty() {
        return Err(Stop::misused(usage::NOTES));
    }
    let text = task.file_text()?.unwrap_or_else(|| task.words(1));
    if trim(&text).is_empty() {
        return Err(thrown("t notes: non-empty \"<prose>\" (or --file <path>) is required"));
    }
    let path = rewrite(task, "notes", &id, |rest| Ok(with_notes(rest, &text))).map_err(thrown)?;
    task.refresh();
    let path = task.relative(&path);
    task.say(format!("notes: {id} + {path}"));
    Ok(())
}

fn with_body(rest: &str, text: &str) -> String {
    let (_, tail) = split_history(rest);
    let lead = &rest[..rest.len() - rest.trim_start_matches(is_space).len()];
    let lead = if lead.is_empty() { "\n\n" } else { lead };
    let gap = if tail.is_empty() { "" } else { "\n" };
    let body = format!("{lead}{}\n{gap}{tail}", trim(text));
    if rest.contains("\r\n") { body.replace("\r\n", "\n").replace('\n', "\r\n") } else { body }
}

pub fn edit(task: &mut Task) -> Done {
    let id = task.word(0).to_string();
    let (Some(section), Some(_)) = (task.flags.text("section").map(str::to_string), task.flags.text("file")) else {
        return Err(Stop::misused(usage::EDIT));
    };
    if id.is_empty() {
        return Err(Stop::misused(usage::EDIT));
    }
    let text = task.file_text()?.unwrap_or_default();
    let Some(heading) = SECTIONS.into_iter().find(|known| known.to_lowercase() == section.to_lowercase()) else {
        return Err(thrown(format!("t edit: --section is one of {} (got '{section}')", SECTIONS.join(" | "))));
    };
    if trim(&text).is_empty() {
        return Err(thrown("t edit: the --file draft is empty — nothing to replace the section with"));
    }
    let line = format!("- [{}] (edit) {heading} replaced", stamp(task.call.now_ms));
    let change = |rest: &str| {
        if heading == BODY && pattern!(r"-D\d+$").is_match(&id) && rejected_answer_problem(rest).is_none() {
            if let Some(problem) = rejected_answer_problem(&text) {
                return Err(format!("t edit: {problem}"));
            }
        }
        let replaced = if heading == BODY { Some(with_body(rest, &text)) } else { replace_section(rest, heading, &text) };
        let replaced = replaced.ok_or_else(|| format!("t edit: {id} has no ## {heading} section to replace"))?;
        Ok(append_under_section(&replaced, "History", &line))
    };
    let path = rewrite(task, "edit", &id, change).map_err(thrown)?;
    task.refresh();
    let path = task.relative(&path);
    task.say(format!("edit: {id} {heading} replaced in {path}"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_come_before_the_history_when_the_item_has_none() {
        assert_eq!(with_notes("\nText\n\n## History\n- a\n", "one \n"), "\nText\n\n## Notes\none\n\n## History\n- a\n");
        assert_eq!(with_notes("\n## Notes\none\n\n## History\n- a\n", "two"), "\n## Notes\none\n\ntwo\n\n## History\n- a\n");
    }

    #[test]
    fn a_new_body_keeps_the_history_and_the_line_ends() {
        assert_eq!(with_body("\r\n\r\nold\r\n\r\n## History\r\n- a\r\n", "new\ntext"), "\r\n\r\nnew\r\ntext\r\n\r\n## History\r\n- a\r\n");
        assert_eq!(with_body("old", " new "), "\n\nnew\n");
    }
}
