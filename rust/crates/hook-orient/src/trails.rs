//! Where a `doing` ticket came from (trail-on-action, `renderTrail` of scripts/provenance.mjs and `walkAncestry` of
//! scripts/q-model.mjs): its ancestors, decisions first. Items, their text and their frontmatter come from the database.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use kit_store::cache::{documents, fronts, Document, Front, Wanted};
use kit_store::tickets::id_utils::compare_ids;
use regex::Regex;

use crate::Ctx;

const TRAILS_SHOWN: usize = 2;
const ROWS_SHOWN: usize = 5;
const SUMMARY_CLIP: usize = 80;
/// The frontmatter keys that point at an ancestor, with the name of each edge; `links` is a list beside them.
const ANCESTOR_KEYS: [(&str, &str); 6] = [
    ("parent", "parent"),
    ("supersedes", "supersedes"),
    ("regressed_from", "regressed_from"),
    ("regression_of", "regressed_from"),
    ("introduced_by", "introduced_by"),
    ("causing_commit", "caused_by"),
];

static ID_SHAPE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z][A-Za-z0-9]*-[A-Za-z]?[0-9]+$").expect("fixed pattern"));
static SHA_SHAPE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^[0-9a-f]{7,40}$").expect("fixed pattern"));
static WIKILINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[([A-Za-z]+-[A-Za-z]?[0-9]+)\]\]").expect("fixed pattern"));

/// One project's items: their text and frontmatter by id.
#[derive(Default)]
struct Scope {
    texts: HashMap<String, Document>,
    fronts: HashMap<String, Front>,
}

struct Graph<'a, 'c> {
    ctx: &'a Ctx<'c>,
    scopes: HashMap<String, Scope>,
}

impl Graph<'_, '_> {
    /// The items of the project an id names; a commit or a project the database lacks has none.
    fn scope(&mut self, id: &str) -> &Scope {
        let key = id.split_once('-').map_or("", |(key, _)| key).to_string();
        let env = &self.ctx.call.env;
        self.scopes.entry(key.clone()).or_insert_with(|| {
            if key.is_empty() {
                return Scope::default();
            }
            let texts = documents(env, &key, &[], &[]).unwrap_or_default();
            let fronts = fronts(env, &key, &Wanted::default()).unwrap_or_default();
            Scope {
                texts: texts.into_iter().map(|d| (d.id.clone(), d)).collect(),
                fronts: fronts.into_iter().map(|f| (f.id.clone(), f)).collect(),
            }
        })
    }

    /// The outbound (edge, target) pairs of an item that lead to an ancestor, in the database's order.
    fn edges(&mut self, id: &str) -> Vec<(&'static str, String)> {
        let scope = self.scope(id);
        let mut links: Vec<String> = scope.fronts.get(id).map(|f| f.list("links")).unwrap_or_default();
        if let Some(text) = scope.texts.get(id) {
            links.extend(WIKILINK.captures_iter(&text.body).map(|c| c[1].to_string()));
        }
        let mut seen = HashSet::new();
        links.retain(|to| seen.insert(to.clone()));
        let mut out: Vec<(&'static str, String)> = links.into_iter().map(|to| ("link", to)).collect();
        if let Some(front) = scope.fronts.get(id) {
            out.extend(ANCESTOR_KEYS.iter().map(|(key, rel)| (*rel, front.field(key).to_string())).filter(|(_, to)| !to.is_empty()));
        }
        out
    }
}

struct Row {
    id: String,
    store: String,
    rel: &'static str,
    depth: usize,
    summary: String,
    more: bool,
}

fn gist(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    crate::clip(&text, SUMMARY_CLIP)
}

fn rank(store: &str) -> usize {
    match store {
        "decisions" => 0,
        "research" | "docs" => 1,
        "requests" => 2,
        "questions" => 3,
        "tickets" => 4,
        "notes" => 5,
        _ => 9,
    }
}

fn row(graph: &mut Graph, id: &str, rel: &'static str, depth: usize) -> Row {
    let commit = SHA_SHAPE.is_match(id);
    let node = graph.scope(id).texts.get(id);
    let (store, summary, more) = match node {
        Some(node) if !node.summary.is_empty() => (node.store.clone(), gist(&node.summary), !node.body.is_empty()),
        Some(node) => (node.store.clone(), gist(&node.title), !node.body.is_empty() || node.title.encode_utf16().count() > SUMMARY_CLIP),
        None => (if commit { "commit" } else { "missing" }.to_string(), String::new(), false),
    };
    Row { id: id.to_string(), store, rel, depth, summary, more }
}

/// The ancestors of `start`, each once at its nearest depth; decisions and documents first.
fn ancestry(graph: &mut Graph, start: &str) -> Vec<Row> {
    let mut seen = HashSet::from([start.to_string()]);
    let mut out: Vec<Row> = Vec::new();
    let mut frontier = vec![start.to_string()];
    let mut depth = 0;
    while !frontier.is_empty() {
        depth += 1;
        let mut next = Vec::new();
        for id in frontier {
            for (rel, to) in graph.edges(&id) {
                if seen.contains(&to) || !(ID_SHAPE.is_match(&to) || SHA_SHAPE.is_match(&to)) {
                    continue;
                }
                seen.insert(to.clone());
                out.push(row(graph, &to, rel, depth));
                next.push(to);
            }
        }
        frontier = next;
    }
    out.sort_by(|a, b| rank(&a.store).cmp(&rank(&b.store)).then(a.depth.cmp(&b.depth)).then_with(|| compare_ids(&a.id, &b.id)));
    out
}

/// The trail lines under the in-flight list, for the first two `doing` tickets named.
pub fn lines(ctx: &Ctx, doing: &[&str]) -> Vec<String> {
    let mut graph = Graph { ctx, scopes: HashMap::new() };
    let mut out = Vec::new();
    for id in doing.iter().take(TRAILS_SHOWN) {
        out.push(format!("    trail {id}:"));
        let rows = ancestry(&mut graph, id);
        if rows.is_empty() {
            out.push("      (no antecedents — this item points at nothing upstream)".to_string());
            continue;
        }
        out.extend(rows.iter().take(ROWS_SHOWN).map(|r| {
            let more = if r.more { " ✎" } else { "" };
            format!("      {} ({}, via {}) — {}{more}", r.id, r.store, r.rel, r.summary)
        }));
        if rows.len() > ROWS_SHOWN {
            out.push(format!("      +{} more — q trail <id>", rows.len() - ROWS_SHOWN));
        }
    }
    out
}
