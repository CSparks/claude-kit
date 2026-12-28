//! The decisions and open tickets of a project's `.ai` store as searchable documents (hooks/lib/store-docs.mjs), their
//! text included, all from the database. No store file is opened.

use std::path::Path;
use std::sync::LazyLock;

use kit_base::ids::ID_CITE_SRC;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_store::cache::{amendments, is_indexed, project_documents, Document, Unavailable};
use kit_store::dispatch::superseded_decisions::{replaced_clauses, superseded_ids};
use kit_store::questions::question_grounding::Doc;
use kit_store::tickets::id_utils::read_id_config;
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

/// The body under the frontmatter lines that name what a document replaces.
fn doc(id: &str, kind: &str, name: &str, found: &Document, amends: &str) -> Doc {
    let title = match found.title.as_str() {
        "" => name.get(id.len() + 1..name.len() - ".md".len()).unwrap_or("").replace('-', " "),
        title => title.to_string(),
    };
    let text = format!(
        "---\ntitle: {}\nsummary: {}\nsupersedes: {}\namends: {amends}\n---\n{}\n",
        found.title, found.summary, found.supersedes, found.body
    );
    Doc { id: id.to_string(), kind: kind.to_string(), title, text }
}

/// Every in-force decision and open ticket of the store at `root`; empty for a root that has neither folder.
pub fn store_docs(env: &Env, root: &str) -> Result<Vec<StoreDoc>, Unavailable> {
    read(env, root, &STORES)
}

/// The decisions of [`store_docs`] alone, with no ticket text read.
pub fn decision_docs(env: &Env, root: &str) -> Result<Vec<StoreDoc>, Unavailable> {
    read(env, root, &STORES[..1])
}

fn read(env: &Env, root: &str, wanted: &[(&str, &str)]) -> Result<Vec<StoreDoc>, Unavailable> {
    let folder = |store: &str| jspath::join(Style::native(), &[root, ".ai", store]);
    if !STORES.iter().any(|(store, _)| Path::new(&folder(store)).exists()) {
        return Ok(Vec::new());
    }
    let stores: Vec<&str> = wanted.iter().map(|(store, _)| *store).collect();
    let key = read_id_config(Path::new(&jspath::join(Style::native(), &[root, ".ai"]))).key;
    let found = match project_documents(env, root, &stores, &CLOSED) {
        // A folder with no project key, never read as a project, is none of the database's: nothing to ask it about.
        Err(_) if key.is_empty() && !is_indexed(env, &key)? => return Ok(Vec::new()),
        answer => answer?,
    };
    let amends = amendments(env, &key)?;
    let amends = |id: &str| amends.get(id).map_or("", String::as_str);
    let mut decisions = Vec::new();
    let mut tickets = Vec::new();
    for &(store, kind) in wanted {
        let mut files: Vec<(&str, &Document)> = found
            .iter()
            .filter(|d| d.superseded_by.is_empty())
            .filter_map(|d| Some((d.file.strip_prefix(store)?.strip_prefix('/')?, d)))
            .filter(|(name, _)| !name.contains('/') && name.ends_with(".md"))
            .collect();
        files.sort_by(|a, b| jstext::cmp_utf16(a.0, b.0));
        let into = if kind == "decision" { &mut decisions } else { &mut tickets };
        into.extend(files.into_iter().filter_map(|(name, d)| Some(doc(file_id(name)?, kind, name, d, amends(&d.id)))));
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
