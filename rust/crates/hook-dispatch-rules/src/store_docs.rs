//! The decisions and open tickets of a project's `.ai` store as searchable documents (hooks/lib/store-docs.mjs), their
//! text included, all from the database. No store file is opened.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

use kit_base::ids::ID_CITE_SRC;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_store::cache::{amendments, db_path, is_indexed, project_documents, store_stamp, Document, Unavailable};
use kit_store::dispatch::superseded_decisions::{replaced_clauses, superseded_ids};
use kit_store::questions::question_grounding::Doc;
use kit_store::tickets::id_utils::read_id_config;
use regex::Regex;

use crate::brief_grounding::Judging;
use crate::design_rulings::Listing;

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

/// The decisions of [`store_docs`] alone, with no ticket text read, and what the matchers derive from them.
#[derive(Default)]
pub(crate) struct Decisions {
    pub docs: Vec<StoreDoc>,
    pub judged: OnceLock<Judging>,
    pub listing: OnceLock<Listing>,
}

type Stamp = (i64, f64, f64);
type Kept = HashMap<(String, String), (Stamp, Arc<Decisions>)>;

/// The decisions of the store at `root`, read and derived once while the database holds the same decision files: a
/// process that lives past its event answers the next one from them.
pub(crate) fn decisions(env: &Env, root: &str) -> Result<Arc<Decisions>, Unavailable> {
    static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Mutex::default);
    if !has_stores(root) {
        return Ok(Arc::default());
    }
    let key = (db_path(env), root.to_string());
    let stamp = store_stamp(env, &store_key(root), STORES[0].0)?;
    let kept = || KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, held)) = kept().get(&key).filter(|(at, _)| *at == stamp) {
        return Ok(held.clone());
    }
    let held = Arc::new(Decisions { docs: read(env, root, &STORES[..1])?, ..Decisions::default() });
    kept().insert(key, (stamp, held.clone()));
    Ok(held)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kit_store::cache::testing::hydrated;

    fn decision(root: &Path, id: &str) {
        let folder = root.join(".ai").join("decisions");
        std::fs::create_dir_all(&folder).expect("the store folder");
        std::fs::write(folder.join(format!("{id}-rule.md")), format!("---\nid: {id}\ntitle: A rule\n---\n1. Build at noon.\n")).expect("a decision");
    }

    #[test]
    fn decisions_are_read_once_until_the_database_holds_other_files() {
        let dir = std::env::temp_dir().join(format!("kit-decisions-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        decision(&dir, "KIT-D001");
        let root = dir.to_string_lossy().into_owned();
        let env = hydrated(&root);
        let first = decisions(&env.for_event(), &root).expect("read");
        let next_event = decisions(&env.for_event(), &root).expect("read");
        assert!(Arc::ptr_eq(&first, &next_event), "the next event reads the store again");

        let db = db_path(&env);
        let hydrate = || {
            let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/hydrate-db.mjs");
            assert!(std::process::Command::new("node").arg(script).args(["--root", &root, "--db", &db]).status().expect("node").success());
        };
        let tickets = dir.join(".ai").join("tickets");
        std::fs::create_dir_all(&tickets).expect("the ticket folder");
        std::fs::write(tickets.join("KIT-T001-work.md"), "---\nid: KIT-T001\ntitle: Work\n---\nA ticket.\n").expect("a ticket");
        hydrate();
        let after_ticket = decisions(&env.for_event(), &root).expect("read");
        assert!(Arc::ptr_eq(&first, &after_ticket), "a ticket written makes the decisions be read again");

        decision(&dir, "KIT-D002");
        hydrate();
        let after = decisions(&env.for_event(), &root).expect("read");
        assert_eq!(after.docs.iter().map(|d| d.doc.id.as_str()).collect::<Vec<_>>(), ["KIT-D001", "KIT-D002"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn has_stores(root: &str) -> bool {
    STORES.iter().any(|(store, _)| Path::new(&jspath::join(Style::native(), &[root, ".ai", store])).exists())
}

fn store_key(root: &str) -> String {
    read_id_config(Path::new(&jspath::join(Style::native(), &[root, ".ai"]))).key
}

fn read(env: &Env, root: &str, wanted: &[(&str, &str)]) -> Result<Vec<StoreDoc>, Unavailable> {
    if !has_stores(root) {
        return Ok(Vec::new());
    }
    let stores: Vec<&str> = wanted.iter().map(|(store, _)| *store).collect();
    let key = store_key(root);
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
