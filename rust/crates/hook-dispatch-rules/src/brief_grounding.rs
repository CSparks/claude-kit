//! Which recorded decisions a dispatch brief centres on without naming (hooks/lib/brief-grounding.mjs).

use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;

use kit_base::ids::ID_CITE_SRC;
use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::cache::Unavailable;
use kit_store::dispatch::question_checks::*;
use kit_store::framework_store::{framework_home, keyed_root};
use kit_store::frameworks::frameworks::frameworks_for;
use kit_store::questions::question_grounding::{option_stems, Stems};
use kit_store::questions::stem_rarity::StemRarity;
use kit_store::tickets::js_text::locale_compare;
use regex::Regex;

use crate::context::frameworks_dir;
use crate::js::re;
use crate::question_clause_grounding::decision_clauses;
use crate::store_docs::{decisions, Decisions};

fn has_decisions(root: &str) -> bool {
    Path::new(&jspath::join(Style::native(), &[root, ".ai", "decisions"])).exists()
}

/// `(source, root)`: the stores whose decisions bind the brief. A framework folder with no project key, whether a
/// submodule or the folder asked about, gives way to the store that writes made there go to.
pub fn decision_store_roots(root: &str, env: &Env, kit_root: &str) -> Vec<(String, String)> {
    let mut stores = vec![("project".to_string(), keyed_root(root, env))];
    for framework in frameworks_for(root, &frameworks_dir(kit_root)) {
        let name = framework.name.clone().unwrap_or_default();
        let submodule = framework.submodule.as_deref().filter(|s| !s.is_empty()).map(|s| jspath::join(Style::native(), &[root, s]));
        if let Some(found) = framework_home(submodule, &name, env, has_decisions) {
            stores.push((name, found));
        }
    }
    stores
}

/// The brief without its bracketed tags.
pub fn brief_text(text: &str) -> String {
    re!(r"\[[^\]]*\]").replace_all(text, " ").into_owned()
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecisionMiss {
    pub id: String,
    pub title: String,
    pub source: String,
    /// The title stems found among the brief's central words.
    pub stems: Vec<String>,
}

fn central_stems(text: &str, held: &HashSet<String>, rarity: &StemRarity) -> HashSet<String> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| crate::js::regex(&format!("[a-z][a-z0-9]{{{},}}", GROUNDED_MIN_WORD - 1)));
    let lower = brief_text(text).to_lowercase();
    let mut counts: Vec<(String, usize)> = Vec::new();
    for word in WORD.find_iter(&lower) {
        for stem in option_stems(word.as_str()).iter().filter(|s| held.contains(s.as_str())) {
            match counts.iter_mut().find(|(known, _)| known == stem) {
                Some((_, n)) => *n += 1,
                None => counts.push((stem.clone(), 1)),
            }
        }
    }
    let mut weighed: Vec<(String, f64)> = counts.into_iter().map(|(stem, n)| (stem.clone(), n as f64 * rarity.weight(&stem))).collect();
    weighed.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
    weighed.into_iter().take(BRIEF_CENTRAL_STEMS).map(|(stem, _)| stem).collect()
}

pub(crate) struct Judged {
    pub id: String,
    title: String,
    stems: Stems,
    pub title_stems: Stems,
}

/// A store's decisions as the brief matcher weighs them.
pub(crate) struct Judging {
    /// In the order of the documents they were made from.
    pub docs: Vec<Judged>,
    rarity: StemRarity,
    held: HashSet<String>,
}

pub(crate) fn judging(decisions: &Decisions) -> &Judging {
    decisions.judged.get_or_init(|| {
        let docs: Vec<Judged> = decisions
            .docs
            .iter()
            .map(|d| {
                let stems = option_stems(&format!("{} {}", d.doc.title, decision_clauses(&d.doc.text).join(" ")));
                Judged { id: d.doc.id.clone(), title: d.doc.title.clone(), stems, title_stems: option_stems(&d.doc.title) }
            })
            .collect();
        let rarity = StemRarity::new(docs.iter().map(|d| &d.stems), GROUNDED_CLAUSE_RARE_SHARE, GROUNDED_CLAUSE_RARE_MIN_DF);
        let held = docs.iter().flat_map(|d| d.stems.iter().cloned()).collect();
        Judging { docs, rarity, held }
    })
}

fn store_misses(source: &str, root: &str, env: &Env, text: &str, named: &HashSet<&str>) -> Result<Vec<DecisionMiss>, Unavailable> {
    let kept = decisions(env, root)?;
    let judging = judging(&kept);
    let central = central_stems(text, &judging.held, &judging.rarity);
    Ok(judging
        .docs
        .iter()
        .filter(|d| !named.contains(d.id.as_str()))
        .map(|d| DecisionMiss {
            id: d.id.clone(),
            title: d.title.clone(),
            source: source.to_string(),
            stems: d.title_stems.iter().filter(|s| central.contains(s.as_str())).cloned().collect(),
        })
        .filter(|m| m.stems.len() >= BRIEF_TITLE_CENTRAL_MIN)
        .collect())
}

/// The best misses first, at most the bound. An error means a store could not be read, and nothing was judged.
pub fn brief_decision_misses(root: &str, text: &str, env: &Env, kit_root: &str) -> Result<Vec<DecisionMiss>, Unavailable> {
    static CITE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(ID_CITE_SRC).ok());
    let named: HashSet<&str> = CITE.iter().flat_map(|c| c.find_iter(text)).map(|m| m.as_str()).collect();
    let mut misses = Vec::new();
    for (source, store) in decision_store_roots(root, env, kit_root) {
        misses.extend(store_misses(&source, &store, env, text, &named)?);
    }
    misses.sort_by(|a, b| b.stems.len().cmp(&a.stems.len()).then_with(|| locale_compare(&a.id, &b.id)));
    misses.truncate(BRIEF_DECISIONS_TOP);
    Ok(misses)
}
