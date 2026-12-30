//! The items of one store read from its files, for the verbs that ask what the database does not hold (scripts/db-parse.mjs).

use std::path::Path;

use kit_base::jstext::trim;
use kit_base::local_files;
use kit_base::local_path::LocalPath;
use kit_store::cache::parse::{row_of, Row};
use kit_store::cache::trail::{clip, store_rank, GIST_UNITS};
use kit_store::questions::js::utf16_len;
use kit_store::tickets::frontmatter::{field, frontmatter_block, list_field, strip_comment};
use kit_store::tickets::id_utils::{compare_ids, id_from_filename,read_id_config, stat_store_files, StoreFile};
use serde_json::{json, Value};

use super::{Asked, MORE, OPEN};
use crate::ctx::join;
use crate::index::parallel;

pub struct Scanned {
    pub row: Row,
    /// The files a ticket names.
    pub files: Vec<String>,
    /// The paths a decision governs, `*` for anything.
    pub paths: Vec<String>,
    /// The word a decision governs by, "" for none.
    pub scope_word: String,
    /// The label of the captures that belong together, "" for none.
    pub topic: String,
}

/// A `key: value` line of the body, as `cap` writes them under a capture.
fn body_field(body: &str, key: &str) -> String {
    let value = body.split(['\n', '\r']).find_map(|line| line.strip_prefix(key)?.strip_prefix(':')).unwrap_or_default();
    let value = trim(strip_comment(value));
    let value = value.strip_prefix(['"', '\'']).unwrap_or(value);
    value.strip_suffix(['"', '\'']).unwrap_or(value).to_string()
}

fn scanned(text: &str, file: &StoreFile, key: &str) -> Scanned {
    let block = frontmatter_block(text);
    let mut row = row_of(text, file, key);
    let named = id_from_filename(&file.file);
    if !named.is_empty() && field(block, "id").is_empty() {
        row.id = named.to_string();
    }
    let topic = Some(field(block, "topic")).filter(|topic| !topic.is_empty()).unwrap_or_else(|| body_field(&row.body, "topic"));
    Scanned { files: list_field(block, "files"), paths: list_field(block, "paths"), scope_word: field(block, "scope"), topic, row }
}

/// Every item of the store at `root`, in the order of its folders and files. A file that is gone by now is left out.
pub fn items(root: &LocalPath) -> Vec<Scanned> {
    let ai_dir = join(&[root.as_str(), ".ai"]);
    let key = read_id_config(Path::new(&ai_dir)).key;
    let read = |file: &StoreFile| local_files::read(&join(&[&ai_dir, &file.rel_path])).ok().map(|bytes| scanned(&String::from_utf8_lossy(&bytes), file, &key));
    parallel::map(&stat_store_files(Path::new(&ai_dir)), read).into_iter().flatten().collect()
}

impl Scanned {
    /// A decision holds until another replaces it; a ticket only while it is open.
    pub fn is_in_force(&self) -> bool {
        let row = &self.row;
        let is_superseded = row.status == "superseded" || row.links.iter().any(|(rel, _)| *rel == "superseded_by");
        !row.archived && !is_superseded && if row.store == "decisions" { row.status != "rejected" } else { OPEN.contains(&row.status.as_str()) }
    }

    /// The line that stands for the item.
    pub fn gist(&self) -> String {
        clip(if self.row.summary.is_empty() { &self.row.title } else { &self.row.summary }, GIST_UNITS)
    }

    /// The mark of an item with more to read than its line.
    pub fn more(&self) -> &'static str {
        if self.row.body.is_empty() { "" } else { MORE }
    }

    pub fn has_long_title(&self) -> bool {
        utf16_len(&self.row.title) > GIST_UNITS
    }
}

/// Decisions first, then by number.
pub fn in_order(mut found: Vec<(&Scanned, Value)>) -> Value {
    found.sort_by(|(a, _), (b, _)| store_rank(&a.row.store).cmp(&store_rank(&b.row.store)).then_with(|| compare_ids(&a.row.id, &b.row.id)));
    Value::Array(found.into_iter().map(|(_, row)| row).collect())
}

/// `q mentions <agent>`: the comments that call an agent, read or not (scripts/comments.mjs).
pub fn mentions(asked: &Asked) -> Result<Value, crate::Stop> {
    let agent = asked.args.first().filter(|agent| !agent.is_empty()).ok_or_else(|| crate::Stop::message("mentions needs an <agent>: q mentions <agent>"))?;
    let read = kit_store::comments::acknowledged(asked.root.as_str(), agent);
    let mut rows = Vec::new();
    for item in items(asked.root).iter().filter(|item| item.row.store == "tickets") {
        for comment in kit_store::comments::parse_comments(&item.row.body).into_iter().filter(|comment| comment.mentions(agent)) {
            let named = format!("{}#{}", item.row.id, comment.ordinal);
            let state = if read.contains(&named) { "read" } else { "unread" };
            rows.push(json!({ "id": item.row.id, "ref": named, "state": state, "ts": comment.ts, "from": format!("@{}", comment.author), "text": clip(&comment.text, GIST_UNITS) }));
        }
    }
    Ok(Value::Array(rows))
}
