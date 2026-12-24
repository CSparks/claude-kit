//! The decisions and open tickets of a project's `.ai` store as searchable documents (hooks/lib/store-docs.mjs).

use std::io;
use std::path::Path;
use std::sync::LazyLock;

use kit_base::ids::ID_CITE_SRC;
use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_store::dispatch::superseded_decisions::{replaced_clauses, superseded_ids};
use kit_store::questions::question_grounding::Doc;
use kit_store::tickets::frontmatter::{field, frontmatter_block};
use regex::Regex;

const CLOSED: [&str; 8] = ["done", "lapsed", "superseded", "wontfix", "rejected", "retired", "reversed", "withdrawn"];

#[derive(Clone, Debug)]
pub struct StoreDoc {
    pub doc: Doc,
    /// The clause numbers of a decision that a replacing line names.
    pub replaced: Vec<u64>,
}

fn file_id(file: &str) -> Option<&str> {
    static ID: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(&format!("^({ID_CITE_SRC})-")).ok());
    ID.as_ref()?.captures(file)?.get(1).map(|m| m.as_str())
}

fn read_dir(root: &str, dir: &str, kind: &str) -> io::Result<Vec<Doc>> {
    let path = jspath::join(Style::native(), &[root, ".ai", dir]);
    if !Path::new(&path).exists() {
        return Ok(Vec::new());
    }
    let mut files = std::fs::read_dir(&path)?.map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned())).collect::<io::Result<Vec<_>>>()?;
    files.sort_by(|a, b| jstext::cmp_utf16(a, b));
    let mut docs = Vec::new();
    for file in files {
        let Some(id) = file_id(&file).map(str::to_string) else { continue };
        if !file.ends_with(".md") {
            continue;
        }
        let bytes = std::fs::read(jspath::join(Style::native(), &[&path, &file]))?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let meta = frontmatter_block(&text);
        if CLOSED.contains(&field(meta, "status").to_lowercase().as_str()) || !field(meta, "superseded_by").is_empty() {
            continue;
        }
        let title = match field(meta, "title") {
            t if t.is_empty() => file.get(id.len() + 1..file.len() - ".md".len()).unwrap_or("").replace('-', " "),
            t => t,
        };
        docs.push(Doc { id, kind: kind.to_string(), title, text });
    }
    Ok(docs)
}

/// Every in-force decision and open ticket; a missing folder is empty, an unreadable one is an error.
pub fn store_docs(root: &str) -> io::Result<Vec<StoreDoc>> {
    let decisions = read_dir(root, "decisions", "decision")?;
    let texts: Vec<String> = decisions.iter().map(|d| d.text.clone()).collect();
    let whole = superseded_ids(&texts);
    let clauses = replaced_clauses(&texts);
    let mut docs: Vec<StoreDoc> = decisions
        .into_iter()
        .filter(|d| !whole.contains(&d.id))
        .map(|doc| {
            let replaced = clauses.iter().find(|(id, _)| *id == doc.id).map(|(_, n)| n.clone()).unwrap_or_default();
            StoreDoc { doc, replaced }
        })
        .collect();
    docs.extend(read_dir(root, "tickets", "ticket")?.into_iter().map(|doc| StoreDoc { doc, replaced: Vec::new() }));
    Ok(docs)
}
