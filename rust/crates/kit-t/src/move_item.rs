//! `t move`: an item goes to the store of another project (scripts/t-move.mjs). Its text and history go along. A capture
//! keeps its name; any other item gets an id of the new project and keeps its old one under `aka`. What stays behind points
//! to the new place. The new file is written first, so a failure in between loses nothing.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::jstext::is_space;
use kit_base::{local_files, paths};
use kit_store::cache::parse::{read_row, Row};
use kit_store::command::{file_error, Call};
use kit_store::tickets::frontmatter::{list_field, set_field, split_frontmatter};
use kit_store::tickets::id_utils::{stat_store_files, STORE_TYPE};
use kit_store::tickets::md_body::{append_under_section, stamp};

use crate::inbox::{to_triaged, INBOX};
use crate::item_file::{read, write};
use crate::pattern::pattern;
use crate::reserve::reserve;
use crate::{key_of, thrown, usage, Done, Stop, Task};

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn name_of(path: &str) -> &str {
    jspath::basename(Style::native(), path)
}

/// Two project folders and the item that goes from one to the other.
struct Move<'a> {
    call: &'a Call,
    from: &'a str,
    to: &'a str,
    item: Row,
}

struct Moved {
    /// The new id, or the file name of a capture.
    to: String,
    /// The file left behind, from the store folder.
    pointer: String,
}

fn item_of(root: &str, id: &str) -> Result<Row, String> {
    let (ai, key) = (join(&[root, ".ai"]), key_of(root));
    for file in stat_store_files(Path::new(&ai)) {
        let row = read_row(&ai, &file, &key).map_err(|why| file_error(&why, "open", &join(&[&ai, &file.rel_path])))?;
        if row.id.to_lowercase() == id.to_lowercase() {
            return Ok(row);
        }
    }
    Err(format!("t move: no item '{id}' in {ai} — ids come from q (q inbox / q open), never guessed"))
}

impl Move<'_> {
    fn source(&self) -> String {
        join(&[self.from, ".ai", &self.item.file])
    }

    /// Writes the item into a folder of the other store, which has no file of that name.
    fn deliver(&self, store: &str, file: &str, text: &str) -> Result<(), String> {
        let folder = join(&[self.to, ".ai", store]);
        let path = join(&[&folder, file]);
        if local_files::exists(&path) {
            return Err(format!("t move: {path} already exists"));
        }
        std::fs::create_dir_all(&folder).map_err(|why| file_error(&why, "mkdir", &folder))?;
        write(self.call, &path, text)
    }

    /// The error of a source that could not be marked once its copy was there.
    fn unmarked(&self, to: &str, why: &str) -> String {
        format!("t move: {} is now {to} in {}, but its old file {} is not marked as moved ({why}). Do not move it again", self.item.id, self.to, self.source())
    }

    fn capture(&self) -> Result<Moved, String> {
        let file = name_of(&self.item.file).to_string();
        let text = read(&self.source())?;
        let text = text.trim_end_matches(is_space);
        self.deliver(INBOX, &file, &format!("{text}\nmoved-from: {} {}\n", name_of(self.from), self.item.id))?;
        let marked = write(self.call, &self.source(), &format!("{text}\nmoved-to: {}/{INBOX}/{file}\n", name_of(self.to)));
        let pointer = marked.and_then(|()| to_triaged(self.call, &join(&[self.from, ".ai"]), &file)).map_err(|why| self.unmarked(&file, &why))?;
        Ok(Moved { to: file, pointer })
    }

    fn keyed(&self) -> Result<Moved, String> {
        let Row { id: old, store, file, .. } = &self.item;
        let text = read(&self.source())?;
        let parts = split_frontmatter(&text).ok_or_else(|| format!("t move: {file} has no frontmatter — a durable item needs one to be re-keyed"))?;
        let new = reserve(self.call, self.to, store)?;
        let mut aka = list_field(parts.fm, "aka");
        if !aka.contains(old) {
            aka.push(old.clone());
        }
        let stem = name_of(file).trim_end_matches(".md");
        let slug = pattern!(r"^[A-Za-z][A-Za-z0-9]*-[A-Za-z]?\d+-?").replace(stem, "");
        let slug = if slug.is_empty() { "item" } else { &slug };
        let whole = |front: &str, said: &str| {
            let line = format!("- [{}] (comment) {said}", stamp(self.call.now_ms));
            append_under_section(&format!("{}{front}{}{}", parts.open, parts.close, parts.rest), "History", &line)
        };
        let front = set_field(&set_field(parts.fm, "id", &new), "aka", &format!("[{}]", aka.join(", ")));
        self.deliver(store, &format!("{new}-{slug}.md"), &whole(&front, &format!("moved from {} as {old}", name_of(self.from))))?;
        let front = set_field(&set_field(parts.fm, "moved_to", &new), "status", "superseded");
        write(self.call, &self.source(), &whole(&front, &format!("moved to {new} — this copy is a pointer"))).map_err(|why| self.unmarked(&new, &why))?;
        Ok(Moved { to: new, pointer: file.clone() })
    }
}

/// The project folder at or above the path a word names.
fn destination(task: &Task, word: &str) -> Result<String, String> {
    let to = paths::store_root(&task.call.resolve(word)).ok_or_else(|| format!("t move: '{word}' has no .ai/config.yml above it — it is not an adopted repo"))?;
    let real = |path: &str| jspath::realpath(path).unwrap_or_else(|| path.to_string());
    if real(&to) == real(&task.root) { Err("t move: source and destination are the same store".to_string()) } else { Ok(to) }
}

pub fn move_item(task: &mut Task) -> Done {
    let [id, word] = [0, 1].map(|at| task.word(at).to_string());
    if id.is_empty() || word.is_empty() {
        return Err(Stop::misused(usage::MOVE));
    }
    let root = task.root.clone();
    let item = item_of(&root, &id).map_err(thrown)?;
    let to = destination(task, &word).map_err(thrown)?;
    let (id, store) = (item.id.clone(), item.store.clone());
    let going = Move { call: task.call, from: &root, to: &to, item };
    let moved = match store.as_str() {
        INBOX => going.capture(),
        keyed if STORE_TYPE.iter().any(|(name, _)| *name == keyed) => going.keyed(),
        other => Err(format!("t move: store '{other}' mints no ids — only captures and keyed items move")),
    }
    .map_err(thrown)?;
    task.refresh();
    task.refresh_at(&to);
    task.say(format!("move: {id} → {} in {to} (pointer left at {})", moved.to, moved.pointer));
    Ok(())
}
