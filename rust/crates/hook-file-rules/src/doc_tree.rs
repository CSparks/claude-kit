//! The documentation tree (scripts/doc-tree.mjs): every crate and concern folder carries a header doc, the trunk
//! README points down and `docs/TREE.md` is generated from the units. A repo has adopted the tree once that index
//! exists. Units are the repo root, every manifest folder, and every folder directly holding source whose parent is a
//! unit (or a unit's `src/` or `lib/`). The lint and the command line stay JavaScript: no hook runs them.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use kit_base::jspath::{join, normalize, Style};
use kit_base::jstext;
use kit_base::tree_walk::{is_source, walk_tree, DirEntries, MANIFESTS};
use kit_store::config::legacy_dir;
use kit_store::tickets::js_text::locale_compare;

use crate::pattern::lazy;

pub const HEADER: &str = "README.md";
pub const INDEX_REL: &str = "docs/TREE.md";
const INDEX_DIR: &str = "docs/";
pub const TRUNK_MAX_LINES: usize = 80;
pub const HEADER_MAX_LINES: usize = 60;
const PURPOSE_MAX: usize = 140;
const ALWAYS_ROOTS: &[&str] = &["CLAUDE.md", "AGENTS.md", "README.md", "CHANGELOG.md", "CONTRIBUTING.md", "SECURITY.md"];
const NON_CONCERN: &[&str] = &["tests", "test", "benches", "examples", "__tests__", "fixtures"];

/// The folders of a repo in walk order, looked up by slashed relative path ("" is the root).
pub struct Tree {
    dirs: Vec<(String, DirEntries)>,
    at: HashMap<String, usize>,
}

impl Tree {
    pub fn walk(root: &str) -> Tree {
        let dirs = walk_tree(root, &legacy_dir(root));
        let at = dirs.iter().enumerate().map(|(i, (rel, _))| (rel.clone(), i)).collect();
        Tree { dirs, at }
    }

    pub fn get(&self, rel: &str) -> Option<&DirEntries> {
        self.at.get(rel).map(|&i| &self.dirs[i].1)
    }

    pub fn dirs(&self) -> &[(String, DirEntries)] {
        &self.dirs
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitKind {
    Root,
    Crate,
    Concern,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub dir: String,
    pub kind: UnitKind,
}

fn parent_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn base_of(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

fn join_rel(rel: &str, name: &str) -> String {
    if rel.is_empty() { name.to_string() } else { format!("{rel}/{name}") }
}

fn has_manifest(tree: &Tree, rel: &str) -> bool {
    tree.get(rel).is_some_and(|e| e.files.iter().any(|f| MANIFESTS.contains(&f.as_str())))
}

fn is_unit_root(tree: &Tree, rel: &str) -> bool {
    rel.is_empty() || has_manifest(tree, rel)
}

/// What the folder `rel` of a walked tree is, `None` when it is no unit.
pub fn unit_kind(tree: &Tree, rel: &str) -> Option<UnitKind> {
    let entry = tree.get(rel)?;
    if rel.is_empty() {
        let any = tree.dirs.iter().any(|(_, e)| e.files.iter().any(|f| is_source(f)));
        return (any || has_manifest(tree, "")).then_some(UnitKind::Root);
    }
    if has_manifest(tree, rel) {
        return Some(UnitKind::Crate);
    }
    let base = base_of(rel);
    if !entry.files.iter().any(|f| is_source(f)) || NON_CONCERN.contains(&base) {
        return None;
    }
    let source_dir = |name: &str| name == "src" || name == "lib";
    let parent = parent_of(rel);
    if is_unit_root(tree, parent) {
        return (!source_dir(base)).then_some(UnitKind::Concern);
    }
    (source_dir(base_of(parent)) && is_unit_root(tree, parent_of(parent))).then_some(UnitKind::Concern)
}

/// Every unit, sorted by folder.
pub fn find_units(tree: &Tree) -> Vec<Unit> {
    let mut units: Vec<Unit> = tree
        .dirs
        .iter()
        .filter_map(|(rel, _)| unit_kind(tree, rel).map(|kind| Unit { dir: rel.clone(), kind }))
        .collect();
    units.sort_by(|a, b| locale_compare(&a.dir, &b.dir));
    units
}

fn cut_units(text: &str, max: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().take(max).collect();
    String::from_utf16_lossy(&units)
}

fn clean(text: &str) -> String {
    let unlinked = lazy!(r"\[([^\]]*)\]\([^)]*\)").replace_all(text, "$1");
    let plain = unlinked.replace(['`', '*', '_'], "");
    cut_units(jstext::trim(&plain), PURPOSE_MAX)
}

/// The one-line purpose of a header doc: the first prose line, else the first heading.
pub fn purpose_of(text: &str) -> String {
    let mut heading = String::new();
    let mut in_fence = false;
    for raw in text.split('\n') {
        let line = jstext::trim(raw);
        if line.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        let skipped = line.is_empty() || line.starts_with("<!--") || line.starts_with("[![");
        if in_fence || skipped || lazy!(r"^[-=*_]{3,}$").is_match(line) {
            continue;
        }
        if line.starts_with('#') {
            if heading.is_empty() {
                heading = lazy!(r"^#+{S}*").replace(line, "").into_owned();
            }
            continue;
        }
        if lazy!(r"^(?:[-*>]|[0-9]+\.){S}").is_match(line) || line.starts_with('|') {
            continue;
        }
        return clean(line);
    }
    clean(&heading)
}

fn read(root: &str, rel: &str) -> Option<String> {
    fs::read(join(Style::native(), &[root, rel])).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn read_header(root: &str, dir: &str) -> Option<String> {
    read(root, &join_rel(dir, HEADER))
}

/// Each unit with the number of units above it.
fn nest(units: &[Unit]) -> Vec<(&Unit, usize)> {
    let above = |unit: &Unit| {
        units
            .iter()
            .filter(|o| o.dir != unit.dir && (o.dir.is_empty() || unit.dir.starts_with(&format!("{}/", o.dir))))
            .count()
    };
    units.iter().map(|u| (u, above(u))).collect()
}

fn purpose_line(text: &str) -> String {
    Some(purpose_of(text)).filter(|p| !p.is_empty()).unwrap_or_else(|| "(no purpose line)".to_string())
}

/// The generated text of `docs/TREE.md` for `root`.
pub fn build_index(root: &str, tree: &Tree) -> String {
    let mut out: Vec<String> = [
        "# Doc tree",
        "",
        "Generated by `node scripts/doc-tree.mjs index --write` — do not edit. One entry per crate or",
        "concern folder; read the trunk, then descend only the branch you need.",
        "",
    ]
    .map(str::to_string)
    .to_vec();
    let units = find_units(tree);
    for (unit, depth) in nest(&units) {
        let name = if unit.dir.is_empty() { "." } else { &unit.dir };
        let pad = "  ".repeat(depth);
        let Some(text) = read_header(root, &unit.dir) else {
            out.push(format!("{pad}- `{name}` — (no header doc)"));
            continue;
        };
        // The index sits in `docs/`: a header below it is beside the index, any other one level up.
        let header = join_rel(&unit.dir, HEADER);
        let link = header.strip_prefix(INDEX_DIR).map_or_else(|| format!("../{header}"), str::to_string);
        out.push(format!("{pad}- [{name}]({link}) — {}", purpose_line(&text)));
    }
    out.join("\n") + "\n"
}

/// The index entries one level below the root.
pub fn trunk_map(root: &str) -> Vec<String> {
    let tree = Tree::walk(root);
    let units = find_units(&tree);
    nest(&units)
        .into_iter()
        .filter(|(_, depth)| *depth <= 1)
        .map(|(unit, depth)| {
            let purpose = read_header(root, &unit.dir).map_or_else(|| "(no header doc)".to_string(), |t| purpose_line(&t));
            let name = if unit.dir.is_empty() { "." } else { &unit.dir };
            format!("{}{name} — {purpose}", "  ".repeat(depth))
        })
        .collect()
}

/// `decodeURIComponent`, the text itself when it cannot be decoded.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        let pair = bytes.get(i + 1..i + 3).filter(|p| p.iter().all(u8::is_ascii_hexdigit));
        let value = pair.and_then(|p| std::str::from_utf8(p).ok()).and_then(|p| u8::from_str_radix(p, 16).ok());
        let Some(value) = value else { return text.to_string() };
        out.push(value);
        i += 3;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

/// The repo-relative paths a markdown file links to: inline and reference links, a leading `/` meaning the repo root,
/// and a link to a folder also naming that folder's header doc.
pub fn doc_link_targets(from_rel: &str, text: &str) -> Vec<String> {
    let inline = lazy!(r"\]\(<?([^)#>\t\n\x0B\x0C\r \x{A0}\x{2028}\x{2029}\x{FEFF}]+)");
    let reference = lazy!(r"(?m)^ {0,3}\[[^\]]+\]:{S}*<?([^>#\t\n\x0B\x0C\r \x{A0}\x{2028}\x{2029}\x{FEFF}]+)");
    let external = lazy!(r"^(?:(?i-u:[a-z])(?i-u:[a-z0-9+.-])*:|//)");
    let links = inline.captures_iter(text).chain(reference.captures_iter(text));
    let mut out = Vec::new();
    for found in links {
        let link = &found[1];
        if external.is_match(link) {
            continue;
        }
        let path = decoded(link);
        let joined = match path.strip_prefix('/') {
            Some(from_root) => from_root.to_string(),
            None => join_rel(parent_of(from_rel), &path),
        };
        let target = normalize(Style::Posix, &joined);
        let target = target.strip_suffix('/').unwrap_or(&target).to_string();
        let header = join_rel(&target, HEADER);
        out.extend([target, header]);
    }
    out
}

fn markdown_files(tree: &Tree) -> Vec<String> {
    let license = lazy!(r"^(?i-u:LICENSE|COPYING|NOTICE)");
    tree.dirs
        .iter()
        .flat_map(|(dir, e)| {
            e.files.iter().filter(|f| f.ends_with(".md") && !license.is_match(f)).map(move |f| join_rel(dir, f))
        })
        .collect()
}

/// The doc files no header doc, the index or a root doc reaches by links.
pub fn orphan_docs(root: &str, tree: &Tree) -> Vec<String> {
    let headers: HashSet<String> = find_units(tree).iter().map(|u| join_rel(&u.dir, HEADER)).collect();
    let docs = markdown_files(tree);
    let known: HashSet<&str> = docs.iter().map(String::as_str).collect();
    let mut queue: Vec<String> = docs
        .iter()
        .filter(|p| headers.contains(*p) || *p == INDEX_REL || ALWAYS_ROOTS.contains(&p.as_str()))
        .cloned()
        .collect();
    let mut reached: HashSet<String> = queue.iter().cloned().collect();
    while let Some(current) = queue.pop() {
        let Some(text) = read(root, &current) else { continue };
        for target in doc_link_targets(&current, &text) {
            if known.contains(target.as_str()) && reached.insert(target.clone()) {
                queue.push(target);
            }
        }
    }
    docs.iter().filter(|p| !headers.contains(*p) && *p != INDEX_REL && !reached.contains(*p)).cloned().collect()
}

/// True once `root` has adopted the doc tree.
pub fn adopted_doc_tree(root: &str) -> bool {
    Path::new(&join(Style::native(), &[root, INDEX_REL])).exists()
}

#[cfg(test)]
mod tests;
