//! The decisions and open tickets of a project's `.ai` store as searchable documents (hooks/lib/store-docs.mjs). The
//! database names the items; each one it names is opened for its text, which the reader does not give.

use std::io::ErrorKind;
use std::path::Path;
use std::sync::LazyLock;

use kit_base::ids::ID_CITE_SRC;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_store::cache::{project_items, Query, Unavailable};
use kit_store::dispatch::superseded_decisions::{replaced_clauses, superseded_ids};
use kit_store::questions::question_grounding::Doc;
use kit_store::tickets::frontmatter::{field, frontmatter_block};
use regex::Regex;

const CLOSED: [&str; 8] = ["done", "lapsed", "superseded", "wontfix", "rejected", "retired", "reversed", "withdrawn"];
/// Store folder and the kind its documents carry, in the order they are listed.
const STORES: [(&str, &str); 2] = [("decisions", "decision"), ("tickets", "ticket")];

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

fn open(path: &str, file: &str, id: &str, kind: &str) -> Result<Option<Doc>, Unavailable> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Unavailable(format!("{path}: {e}"))),
    };
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let meta = frontmatter_block(&text);
    if CLOSED.contains(&field(meta, "status").to_lowercase().as_str()) || !field(meta, "superseded_by").is_empty() {
        return Ok(None);
    }
    let title = match field(meta, "title") {
        t if t.is_empty() => file.get(id.len() + 1..file.len() - ".md".len()).unwrap_or("").replace('-', " "),
        t => t,
    };
    Ok(Some(Doc { id: id.to_string(), kind: kind.to_string(), title, text }))
}

/// Every in-force decision and open ticket of the store at `root`; empty for a root that has neither folder.
pub fn store_docs(env: &Env, root: &str) -> Result<Vec<StoreDoc>, Unavailable> {
    let folder = |store: &str| jspath::join(Style::native(), &[root, ".ai", store]);
    if !STORES.iter().any(|(store, _)| Path::new(&folder(store)).exists()) {
        return Ok(Vec::new());
    }
    let stores = STORES.map(|(store, _)| store);
    let items = project_items(env, root, Query { stores: &stores, ..Query::default() })?;
    let mut decisions = Vec::new();
    let mut tickets = Vec::new();
    for (store, kind) in STORES {
        let mut files: Vec<(&str, &str)> = items
            .iter()
            .filter(|(item, _)| !CLOSED.contains(&item.status.to_lowercase().as_str()))
            .filter_map(|(item, path)| Some((item.file.strip_prefix(store)?.strip_prefix('/')?, path.as_str())))
            .filter(|(name, _)| !name.contains('/') && name.ends_with(".md"))
            .collect();
        files.sort_by(|a, b| jstext::cmp_utf16(a.0, b.0));
        let into = if kind == "decision" { &mut decisions } else { &mut tickets };
        for (name, path) in files {
            let Some(id) = file_id(name) else { continue };
            into.extend(open(path, name, id, kind)?);
        }
    }
    let texts: Vec<String> = decisions.iter().map(|d: &Doc| d.text.clone()).collect();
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
    docs.extend(tickets.into_iter().map(|doc| StoreDoc { doc, replaced: Vec::new() }));
    Ok(docs)
}
