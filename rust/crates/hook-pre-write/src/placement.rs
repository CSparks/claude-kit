//! Checks about where a file is and what it is the first of: scratch-only agents, pixel sizes in game UI, and a new
//! crate or concern folder with no header doc (hooks/lib/scratch-only.mjs, ui-pixel-gate.mjs, doc-tree-gates.mjs).

use std::path::Path;
use std::sync::LazyLock;

use hook_edit_rules::legacy::realish;
use hook_file_rules::doc_tree::{adopted_doc_tree, unit_kind, Tree, HEADER, HEADER_MAX_LINES};
use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_base::tree_walk::{is_source, MANIFESTS, SKIP_DIRS};
use kit_base::{paths, Env};
use kit_store::exclusions::path_excluded;
use regex::Regex;

const PIXEL_TEXT_UNITS: usize = 100;

static SCRATCH_ONLY: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)(?:^|:)patch-worker$").expect("a fixed pattern"));
static PIXEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u:\b)Val::Px\(\s*-?[0-9]").expect("a fixed pattern"));

fn native() -> Style {
    Style::native()
}

/// The refusal for an agent that may write only scratch files.
pub fn scratch_only(agent: &str, file: &str, cwd: &str, env: &Env) -> Option<String> {
    if !SCRATCH_ONLY.is_match(jstext::trim(agent)) {
        return None;
    }
    let tmp = env.temp_dir();
    let rel = jspath::relative(native(), &jspath::resolve(native(), cwd, &[&tmp]), &jspath::resolve(native(), cwd, &[file]));
    let inside = !rel.is_empty() && !rel.starts_with("..") && !jspath::is_absolute(native(), &rel) && !rel.starts_with(native().sep());
    (!inside).then(|| {
        format!(
            "\n  BLOCKED: {agent} may only Write scratch files (envelopes, drafts), and {file} is not under {tmp}.\n    Write the envelope to the session scratchpad, then: node <kit>/scripts/broker/submit.mjs ... < <envelope>\n    The broker daemon applies patches to the tree; this agent never does.\n  "
        )
    })
}

/// The first line of game Rust that sizes UI in pixels, as `(line number, text)`.
pub fn ui_pixel(file: &str, content: &str, root: &str) -> Option<(usize, String)> {
    if !file.to_ascii_lowercase().ends_with(".rs") || root.is_empty() || !Path::new(&jspath::join(native(), &[root, "rapid-game"])).exists() {
        return None;
    }
    let rel = jspath::slashed(&jspath::relative(native(), root, file));
    if rel.starts_with("..") || rel.starts_with("rapid-game/") {
        return None;
    }
    content.split('\n').enumerate().find(|(_, line)| PIXEL.is_match(line) && !jstext::trim(line).starts_with("//")).map(|(i, line)| {
        let units: Vec<u16> = jstext::trim(line).encode_utf16().take(PIXEL_TEXT_UNITS).collect();
        (i + 1, String::from_utf16_lossy(&units))
    })
}

fn base_of(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

fn parent_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// What the folder `dir` becomes once it holds `name`, when it is no unit without it.
fn unit_once_added(tree: &Tree, dir: &str, name: &str) -> Option<&'static str> {
    let others: Vec<&String> = tree.get(dir).map(|e| e.files.iter().filter(|f| *f != name).collect()).unwrap_or_default();
    let has_manifest = |rel: &str| tree.get(rel).is_some_and(|e| e.files.iter().any(|f| MANIFESTS.contains(&f.as_str()) && !(rel == dir && f == name)));
    let concern_place = || {
        let (base, parent) = (base_of(dir), parent_of(dir));
        let source_dir = |folder: &str| folder == "src" || folder == "lib";
        if ["tests", "test", "benches", "examples", "__tests__", "fixtures"].contains(&base) {
            false
        } else if parent.is_empty() || has_manifest(parent) {
            !source_dir(base)
        } else {
            let above = parent_of(parent);
            source_dir(base_of(parent)) && (above.is_empty() || has_manifest(above))
        }
    };
    let others_source = others.iter().any(|f| is_source(f));
    if dir.is_empty() {
        let any = tree.dirs().iter().any(|(rel, e)| e.files.iter().any(|f| is_source(f) && !(rel.is_empty() && f == name)));
        return (!any && !has_manifest("")).then_some("root");
    }
    let already = has_manifest(dir) || (others_source && unit_kind(tree, dir).is_some()) || (others_source && concern_place());
    if already {
        None
    } else if MANIFESTS.contains(&name) {
        Some("crate")
    } else {
        concern_place().then_some("concern")
    }
}

/// The refusal when `file` is the first of a new crate or concern folder with no header doc, in a repo that adopted
/// the doc tree. `exists`: the file was there before the write.
pub fn missing_header(file: &str, exists: bool, cwd: &str, env: &Env) -> Option<String> {
    let abs = realish(&jspath::resolve(native(), cwd, &[file]));
    let mut existing = jspath::dirname(native(), &abs);
    while !Path::new(&existing).exists() && jspath::dirname(native(), &existing) != existing {
        existing = jspath::dirname(native(), &existing);
    }
    let top = paths::git_root(&existing, env);
    if top.is_empty() || !adopted_doc_tree(&top) {
        return None;
    }
    let root = realish(&top);
    if exists || path_excluded(&root, "doc-tree", &abs) {
        return None;
    }
    let rel = jspath::slashed(&jspath::relative(native(), &root, &abs));
    let name = base_of(&rel);
    if rel.starts_with("..") || (!MANIFESTS.contains(&name) && !is_source(name)) {
        return None;
    }
    let dir = parent_of(&rel);
    if dir.split('/').any(|part| part.starts_with('.') || SKIP_DIRS.contains(&part)) {
        return None;
    }
    let kind = unit_once_added(&Tree::walk(&root), dir, name)?;
    if Path::new(&jspath::join(native(), &[&root, dir, HEADER])).exists() {
        return None;
    }
    let shown = if dir.is_empty() { "." } else { dir };
    let header = jspath::slashed(&jspath::join(native(), &[dir, HEADER]));
    Some(format!(
        "new {kind} folder `{shown}` has no header doc.\nWrite {header} FIRST: what the {kind} is and where to go next (at most {HEADER_MAX_LINES} lines),\nthen regenerate the index: node scripts/doc-tree.mjs index --write"
    ))
}
