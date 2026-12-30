//! The file of a ticket, epic or request (scripts/t/ticket-file.mjs), and how it is written back.

use std::fs;

use kit_base::jspath::{self, Style};
use kit_store::command::{file_error, Call};
use kit_store::store_writes::write_as_verb;
use kit_store::tickets::frontmatter::{field, split_frontmatter};

use crate::pattern::pattern;

const NOT_ITEMS: [&str; 2] = ["_TEMPLATE.md", "INDEX.md"];
const ARCHIVE: &str = "archive";

/// An item's file in the parts it is put together from again.
pub struct Item {
    pub path: String,
    pub file: String,
    /// The store folder: `tickets`, also for an archived one, `epics` or `requests`.
    pub store: String,
    pub archived: bool,
    pub open: String,
    pub fm: String,
    pub close: String,
    pub rest: String,
    /// The file has the `---` block the four parts come from.
    pub has_front: bool,
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

pub fn read(path: &str) -> Result<String, String> {
    fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).map_err(|why| file_error(&why, "open", path))
}

/// Writes a file of the store, on record as a verb's own write.
pub fn write(call: &Call, path: &str, text: &str) -> Result<(), String> {
    write_as_verb(&call.env, path, text, call.now_ms).map_err(|why| file_error(&why, "open", path))
}

impl Item {
    fn read(folder: &str, store: &str, file: &str) -> Result<Item, String> {
        let path = join(&[folder, file]);
        let text = read(&path)?;
        let parts = split_frontmatter(&text);
        let part = |of: Option<&str>| of.unwrap_or_default().to_string();
        Ok(Item {
            file: file.to_string(),
            store: store.trim_end_matches("/archive").to_string(),
            archived: store.ends_with(ARCHIVE),
            open: part(parts.map(|p| p.open)),
            fm: part(parts.map(|p| p.fm)),
            close: part(parts.map(|p| p.close)),
            rest: parts.map_or(text.as_str(), |p| p.rest).to_string(),
            has_front: parts.is_some(),
            path,
        })
    }

    fn id(&self) -> String {
        let given = field(&self.fm, "id");
        if !given.is_empty() {
            return given;
        }
        pattern!(r"[A-Za-z][A-Za-z0-9]*-[A-Za-z]?\d+").find(&self.file).map_or_else(String::new, |id| id.as_str().to_string())
    }

    pub fn field(&self, key: &str) -> String {
        field(&self.fm, key)
    }

    pub fn text(&self) -> String {
        format!("{}{}{}{}", self.open, self.fm, self.close, self.rest)
    }

    pub fn save(&self, call: &Call) -> Result<(), String> {
        write(call, &self.path, &self.text())
    }
}

fn folders(root: &str) -> [(String, &'static str); 4] {
    ["tickets", "tickets/archive", "epics", "requests"].map(|store| (join(&[root, ".ai", store]), store))
}

/// The item files of a folder by name, none when it is not there.
fn item_files(folder: &str) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.retain(|name| name.ends_with(".md") && !NOT_ITEMS.contains(&name.as_str()));
    names.sort();
    names
}

fn is_named(file: &str, id: &str) -> bool {
    file.strip_prefix(id).is_some_and(|rest| rest.starts_with(['-', '.']))
}

/// The ticket, epic or request `id` names. A file named by the id is looked at before all the others are opened.
pub fn find(root: &str, id: &str) -> Result<Item, String> {
    for by_name in [true, false] {
        for (folder, store) in folders(root) {
            for file in item_files(&folder).iter().filter(|file| is_named(file, id) == by_name) {
                let item = Item::read(&folder, store, file)?;
                if item.id() == id {
                    return Ok(item);
                }
            }
        }
    }
    Err(format!("unknown id '{id}' — no ticket, epic or request file carries it (ids are minted by the t verbs, never guessed)"))
}

/// [`find`], refusing a file with no `---` block.
pub fn find_with_front(root: &str, id: &str) -> Result<Item, String> {
    let item = find(root, id)?;
    if item.has_front { Ok(item) } else { Err(format!("{id}: no frontmatter block")) }
}
