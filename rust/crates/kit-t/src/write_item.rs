//! A new item from its store's `_TEMPLATE.md` (scripts/triage/write-item.mjs).

use std::fs;
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_store::command::{file_error, Call};
use kit_store::js::iso_string;
use kit_store::tickets::frontmatter::scalar;
use kit_store::tickets::id_utils::{file_for_id, id_exists};

use crate::cap_text;
use crate::item_file::{read, write};
use crate::pattern::pattern;

const FENCE: &str = "\n---";
/// The opening fence, which is no end of the block.
const OPENING: usize = 3;
const DAY_LETTERS: usize = 10;

#[derive(Default)]
pub struct New<'a> {
    pub store: &'a str,
    pub id: &'a str,
    /// The `type` of a ticket.
    pub kind: Option<&'a str>,
    pub priority: Option<&'a str>,
    pub title: &'a str,
    pub links: &'a [String],
    pub text: &'a str,
}

/// A frontmatter value on one line.
fn one_line(value: &str) -> String {
    trim(&pattern!(r"\s*\r?\n\s*").replace_all(value, " ")).to_string()
}

fn has(front: &str, key: &str) -> bool {
    front.split('\n').any(|line| line.strip_prefix(key).is_some_and(|rest| rest.starts_with(':')))
}

fn set(front: &str, key: &str, value: &str) -> String {
    let line = format!("{key}: {}", one_line(value));
    let mut lines: Vec<&str> = front.split('\n').collect();
    match lines.iter().position(|held| held.strip_prefix(key).is_some_and(|rest| rest.starts_with(':'))) {
        Some(at) => lines[at] = &line,
        None => lines.push(&line),
    }
    lines.join("\n")
}

fn filled(template: &str, new: &New, label: &str, links: &str, now: &str) -> String {
    let end = template.get(OPENING..).and_then(|rest| rest.find(FENCE)).map(|at| at + OPENING);
    let (front, rest) = end.map_or((template, "\n---\n"), |at| template.split_at(at));
    let mut front = set(front, "id", new.id);
    let values = [
        ("type", new.kind.unwrap_or_default()),
        ("priority", new.priority.unwrap_or_default()),
        ("title", label),
        ("date", &now[..DAY_LETTERS]),
        ("created", now),
        ("updated", now),
        ("links", links),
    ];
    for (key, value) in values.into_iter().filter(|(_, value)| !value.is_empty()) {
        if has(&front, key) {
            front = set(&front, key, value);
        }
    }
    // The first `<prompt>` of the template is where the text goes; an HTML comment is none.
    let body = pattern!(r"<[^<>\n!][^<>\n]*>").replace(rest, regex::NoExpand(new.text));
    format!("{front}{body}")
}

fn plain(new: &New, label: &str, links: &str, now: &str) -> String {
    let line = |key: &str, value: Option<&str>| value.map_or_else(String::new, |value| format!("{key}: {value}\n"));
    let (kind, priority) = (line("type", new.kind), line("priority", new.priority));
    format!("---\nid: {}\n{kind}{priority}title: {label}\nlinks: {links}\ncreated: {now}\n---\n\n## Description\n{}\n", new.id, new.text)
}

/// Writes the item and returns its path in the store folder. An id some file already has is refused.
pub fn write_new(call: &Call, ai: &str, new: &New) -> Result<String, String> {
    let folder = jspath::join(Style::native(), &[ai, new.store]);
    fs::create_dir_all(&folder).map_err(|why| file_error(&why, "mkdir", &folder))?;
    let io = |why: std::io::Error| why.to_string();
    if id_exists(Path::new(ai), new.id).map_err(io)? {
        let holder = file_for_id(Path::new(ai), new.id).map_err(io)?;
        return Err(format!(
            "refusing to create '{}': that id already exists ({holder}). The allocator handed back a used id — re-hydrate the cache (node scripts/hydrate-db.mjs) and retry.",
            new.id
        ));
    }
    let (now, links, label) = (iso_string(call.now_ms),format!("[{}]", new.links.join(", ")), cap_text::title(new.title));
    let template = jspath::join(Style::native(), &[&folder, "_TEMPLATE.md"]);
    let text = if Path::new(&template).exists() {
        filled(&read(&template)?, new, &scalar(&label), &links, &now)
    } else {
        plain(new, &scalar(&label), &links, &now)
    };
    let rel = format!("{}/{}-{}.md", new.store, new.id, cap_text::slug(&label, "item"));
    write(call, &jspath::join(Style::native(), &[ai, &rel]), &text)?;
    Ok(rel)
}
