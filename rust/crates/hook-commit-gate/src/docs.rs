//! A commit moves the doc tree with the source it changes (hooks/lib/doc-tree-gates.mjs): in a repo that holds
//! `docs/TREE.md`, a structural change moves a header doc and the index, a doc keeps a parent, and a crate's changed
//! public surface moves its header doc.

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use hook_file_rules::doc_tree::{adopted_doc_tree, build_index, doc_link_targets, orphan_docs, Tree, HEADER, INDEX_REL};
use kit_base::exec::run_status_within;
use kit_base::jspath::{self, Style};
use kit_base::tree_walk::{is_source, MANIFESTS};
use kit_store::registry::{is_trusted_script_root, read_registry, registry_path};
use regex::Regex;

use crate::repo::{Repo, HEAD, INDEX};

const SHOWN: usize = 6;
const CRATES_SCRIPT: &str = "scripts/crates-md.mjs";
const CRATES_REL: &str = "docs/CRATES.md";
const CHOICES_REL: &str = "docs/CHOICES.toml";
const CRATES_CHECK_LIMIT_MS: u64 = 60_000;
const CRATES_OUTPUT_LINES: usize = 8;

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

const QUALIFIERS: &str = r#"(?m)^[ \t]*pub\s+(?:(?:unsafe|async|const|extern(?:\s+"[^"]*")?)\s+)*"#;
static PUB_ITEM: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"{QUALIFIERS}(?:fn|struct|enum|trait|type|const|static|mod|union|macro)\b[^{{;=]*")));
static FUNCTIONAL_ITEM: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"{QUALIFIERS}(?:fn|struct|enum|trait|union)\b[^{{;=]*")));
static IMPL_HEADER: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^[ \t]*(?:unsafe\s+)?impl\b[^{;]*"));
static PUB_USE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^[ \t]*pub\s+use\b[^;]*;"));
static PUB_FIELD: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bpub\s+[A-Za-z_]\w*\s*:[^,;{}=\n]*"));
static LINE_COMMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^\s*//.*$"));

fn declarations(text: &str, patterns: &[&Regex]) -> BTreeSet<String> {
    let code = LINE_COMMENT.replace_all(text.split("#[cfg(test)]").next().unwrap_or(""), "");
    patterns
        .iter()
        .flat_map(|re| re.find_iter(&code).map(|m| m.as_str().split_whitespace().collect::<Vec<_>>().join(" ")))
        .collect()
}

/// The public functions, structs, enums, traits and unions plus every impl header of Rust source.
pub fn functionality(text: &str) -> BTreeSet<String> {
    declarations(text, &[&FUNCTIONAL_ITEM, &IMPL_HEADER])
}

fn surface(text: &str) -> BTreeSet<String> {
    declarations(text, &[&PUB_ITEM, &PUB_USE, &PUB_FIELD])
}

fn join_rel(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") }
}

/// The folder of the nearest manifest above `rel`, "" for the repo's own.
pub fn crate_of(repo: &Repo, rel: &str) -> Option<String> {
    let mut dir = rel;
    loop {
        dir = dir.rsplit_once('/').map_or("", |(up, _)| up);
        if repo.exists(&join_rel(dir, "Cargo.toml")) {
            return Some(dir.to_string());
        }
        if dir.is_empty() {
            return None;
        }
    }
}

/// Every module from lib.rs down to this file is declared `pub mod`.
fn in_public_module(repo: &Repo, krate: &str, source: &str) -> bool {
    if source == "lib.rs" {
        return true;
    }
    let mut modules: Vec<&str> = source.strip_suffix(".rs").unwrap_or(source).split('/').collect();
    if modules.last() == Some(&"mod") {
        modules.pop();
    }
    modules.iter().enumerate().all(|(i, module)| {
        let parent = modules[..i].join("/");
        let files = if i == 0 { vec!["lib.rs".to_string()] } else { vec![format!("{parent}.rs"), format!("{parent}/mod.rs")] };
        let declared = pattern(&format!(r"(?m)^[ \t]*pub\s+mod\s+{}\b", regex::escape(module)));
        files.iter().any(|f| declared.is_match(&repo.read(&join_rel(&join_rel(krate, "src"), f))))
    })
}

/// `(crate, file)` of each Rust file whose public declarations moved from HEAD, `moved(before, after)` saying how.
pub fn changed_surfaces(repo: &Repo, changed: &[String], staged: bool, moved: fn(&str, &str) -> bool) -> Vec<(String, String)> {
    changed
        .iter()
        .filter(|file| file.ends_with(".rs"))
        .filter_map(|file| {
            let krate = crate_of(repo, file)?;
            let prefix = join_rel(&join_rel(&krate, "src"), "");
            if !in_public_module(repo, &krate, file.strip_prefix(&prefix)?) {
                return None;
            }
            let before = repo.text_in(HEAD, file);
            let mut after = if staged { repo.text_in(INDEX, file) } else { String::new() };
            if after.is_empty() {
                after = repo.read(file);
            }
            moved(&before, &after).then(|| (krate, file.clone()))
        })
        .collect()
}

/// Source and manifest paths the commit adds, deletes or renames.
fn structural_paths(repo: &Repo, staged: bool) -> Vec<String> {
    let mut rows = repo.git(&["diff", "--cached", "--name-status", "-M"]);
    if !staged {
        rows.push_str(&repo.git(&[&["diff", "--name-status", "-M"], repo.head()].concat()));
    }
    let mut found: Vec<String> = Vec::new();
    for row in rows.lines() {
        let mut cells = row.split('\t');
        let status = cells.next().unwrap_or("");
        let take = match status.chars().next() {
            Some('A' | 'D') => 1,
            Some('R') => 2,
            _ => 0,
        };
        found.extend(cells.take(take).map(str::to_string));
    }
    if !staged {
        found.extend(repo.git(&["ls-files", "--others", "--exclude-standard"]).lines().map(str::to_string));
    }
    let mut seen = HashSet::new();
    found.retain(|path| {
        let name = path.rsplit('/').next().unwrap_or("");
        seen.insert(path.clone()) && (is_source(name) || MANIFESTS.contains(&name))
    });
    found
}

fn listed(rows: &[String]) -> Vec<String> {
    let mut shown: Vec<String> = rows.iter().take(SHOWN).cloned().collect();
    if rows.len() > SHOWN {
        shown.push(format!("  +{} more", rows.len() - SHOWN));
    }
    shown
}

fn tree_violation(repo: &Repo, tree: &OnceCell<Tree>, changed: &[String], structural: &[String]) -> Option<String> {
    if structural.is_empty() {
        return None;
    }
    if changed.iter().any(|f| f.rsplit('/').next() == Some(HEADER) || f == INDEX_REL) {
        let index = std::fs::read(jspath::join(Style::native(), &[repo.root, INDEX_REL])).ok()?;
        let stale = String::from_utf8_lossy(&index) != build_index(repo.root, tree.get_or_init(|| Tree::walk(repo.root)));
        return stale.then(|| format!("{INDEX_REL} is stale for the current tree — regenerate and stage it:\n  node scripts/doc-tree.mjs index --write"));
    }
    let mut lines = vec![format!(
        "this commit adds, moves, renames or deletes {} source path(s) but changes no header doc or {INDEX_REL}:",
        structural.len()
    )];
    lines.extend(listed(&structural.iter().map(|f| format!("  {f}")).collect::<Vec<_>>()));
    lines.push("Update the affected header doc(s) (README.md in the crate/concern folder) and regenerate the index:".to_string());
    lines.push("  node scripts/doc-tree.mjs index --write".to_string());
    Some(lines.join("\n"))
}

fn orphan_violation(repo: &Repo, tree: &OnceCell<Tree>, changed: &[String], excluded: &dyn Fn(&str) -> bool) -> Option<String> {
    let docs: Vec<&String> = changed.iter().filter(|f| f.ends_with(".md")).collect();
    if docs.is_empty() {
        return None;
    }
    let orphans: HashSet<String> = orphan_docs(repo.root, tree.get_or_init(|| Tree::walk(repo.root))).into_iter().collect();
    let mut found: Vec<(String, String)> =
        docs.iter().filter(|f| orphans.contains(**f)).map(|f| ((*f).clone(), "no parent doc links to it".to_string())).collect();
    for parent in &docs {
        let after = doc_link_targets(parent, &repo.read(parent));
        for child in doc_link_targets(parent, &repo.text_in(HEAD, parent)) {
            if !after.contains(&child) && orphans.contains(&child) && !found.iter().any(|(f, _)| *f == child) {
                found.push((child, format!("{parent} no longer links to it")));
            }
        }
    }
    found.retain(|(f, _)| !excluded(f));
    if found.is_empty() {
        return None;
    }
    let mut lines = vec![format!("this commit leaves {} doc(s) orphaned in the doc tree:", found.len())];
    lines.extend(listed(&found.iter().map(|(f, why)| format!("  {f} — {why}")).collect::<Vec<_>>()));
    lines.push(format!("Link each from its crate/concern header doc ({HEADER}) or a doc that header reaches, then regenerate the index:"));
    lines.push("  node scripts/doc-tree.mjs index --write".to_string());
    Some(lines.join("\n"))
}

fn surface_violation(repo: &Repo, changed: &[String], hits: &[(String, String)]) -> Option<String> {
    let touched = |rel: &str| changed.iter().any(|f| f == rel);
    let indexed = touched(INDEX_REL) || (repo.exists(CRATES_REL) && touched(CRATES_REL));
    let stale: Vec<&(String, String)> = hits.iter().filter(|(krate, _)| !indexed && !touched(&join_rel(krate, HEADER))).collect();
    if stale.is_empty() {
        return None;
    }
    let crates: HashSet<&str> = stale.iter().map(|(krate, _)| krate.as_str()).collect();
    let mut lines = vec![format!(
        "this commit changes the public surface of {} crate(s) without touching its header doc or the generated index:",
        crates.len()
    )];
    lines.extend(listed(&stale.iter().map(|(krate, file)| format!("  {file} (header: {})", join_rel(krate, HEADER))).collect::<Vec<_>>()));
    lines.push("Update the crate's header doc to match, then regenerate the index: node scripts/doc-tree.mjs index --write".to_string());
    Some(lines.join("\n"))
}

fn keeps_crate_index(repo: &Repo) -> bool {
    Path::new(&jspath::join(Style::native(), &[repo.root, CRATES_SCRIPT])).exists()
        && repo.exists(CRATES_REL)
        && is_trusted_script_root(repo.root, &read_registry(&registry_path(repo.env)))
}

/// The repo's own `crates-md.mjs --check`, run only for a root the maintainer trusts.
fn index_violation(repo: &Repo, changed: &[String], surface_changed: bool) -> Option<String> {
    let relevant = surface_changed
        || changed.iter().any(|f| f.rsplit('/').next() == Some("Cargo.toml") || f == CRATES_REL || f == CHOICES_REL);
    if !relevant {
        return None;
    }
    let ran = run_status_within("node", &[CRATES_SCRIPT, "--check"], repo.root, repo.env, CRATES_CHECK_LIMIT_MS);
    if ran.code == 0 || ran.out.contains("ENOENT") || ran.out.contains("node:internal") {
        return None;
    }
    if ran.code != 1 || ran.out.trim().is_empty() {
        return Some(format!("{CRATES_REL} was not checked: `node {CRATES_SCRIPT} --check` ended with {} and said nothing of the list. Run the commit again.", ran.code));
    }
    let mut lines = vec![format!("{CRATES_REL} fails `node {CRATES_SCRIPT} --check`:")];
    lines.extend(ran.out.trim().lines().take(CRATES_OUTPUT_LINES).map(|l| format!("  {l}")));
    lines.push(format!("Regenerate it: node {CRATES_SCRIPT}"));
    Some(lines.join("\n"))
}

/// The first doc-tree refusal of this commit.
pub fn violation(repo: &Repo, changed: &[String], staged: bool, excluded: &dyn Fn(&str) -> bool) -> Option<String> {
    let adopted = adopted_doc_tree(repo.root);
    let indexed = keeps_crate_index(repo);
    if !adopted && !indexed {
        return None;
    }
    let tree = OnceCell::new();
    if adopted {
        let mut structural = structural_paths(repo, staged);
        structural.retain(|f| !excluded(f));
        if let Some(found) = tree_violation(repo, &tree, changed, &structural) {
            return Some(found);
        }
    }
    let files: Vec<String> = changed.iter().filter(|f| !excluded(f)).cloned().collect();
    let hits = changed_surfaces(repo, &files, staged, |before, after| surface(before) != surface(after));
    adopted
        .then(|| orphan_violation(repo, &tree, &files, excluded).or_else(|| surface_violation(repo, changed, &hits)))
        .flatten()
        .or_else(|| indexed.then(|| index_violation(repo, changed, !hits.is_empty())).flatten())
}
