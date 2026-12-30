//! Which files the index covers (scripts/code-index-source.mjs).

use std::collections::{HashMap, HashSet};
use std::fs::FileType;

use kit_base::stat_cache::mtime_ms;
use kit_base::tree_walk::SKIP_DIRS;
use kit_base::{local_files, Env};
use kit_store::dispatch::code_index_extract::classify;
use kit_store::tickets::js_text::locale_compare;

use super::git::output_text;
use super::parallel;
use crate::ctx::{exists, join, relative, Ctx};

const MAX_BYTES: u64 = 1_500_000;
const PROBE_BYTES: u64 = 4096;
const STORES: [&str; 5] = ["tickets", "decisions", "notes", "questions", "inbox"];
const SESSION_FILE: &str = "SESSION.md";
/// Build and cache folders whose untracked files are never indexed, unless they lie under a `src` folder.
const SCRATCH: [&str; 8] = ["target", "node_modules", "dist", "build", "out", "coverage", "__pycache__", ".cache"];
/// How git marks an untracked path, in `ls-files -t` and in a status.
pub(super) const UNTRACKED: &str = "? ";
const NO_EXTENSION: &str = "(no extension)";

/// A tree the index covers: the repo, or a framework submodule whose files carry its path as a prefix.
#[derive(Clone, Debug)]
pub struct Root {
    pub dir: String,
    pub prefix: String,
}

#[derive(Clone, Debug, Default)]
pub struct File {
    pub rel: String,
    pub abs: String,
    pub kind: String,
    pub lang: String,
    pub mtime: f64,
    pub size: u64,
}

pub fn roots(ctx: &Ctx, root: &str) -> Vec<Root> {
    let frameworks = ctx.frameworks(root).into_iter().filter(|framework| exists(&framework.dir));
    let own = Root { dir: root.to_string(), prefix: String::new() };
    std::iter::once(own).chain(frameworks.map(|framework| Root { prefix: format!("{}/", relative(root, &framework.dir)), dir: framework.dir })).collect()
}

pub(super) fn is_scratch(path: &str) -> bool {
    let folders = path.rsplit_once('/').map_or("", |(folders, _)| folders);
    folders.split('/').take_while(|folder| *folder != "src").any(|folder| SCRATCH.contains(&folder))
}

/// Is `rel` an item of a work store: `.ai/<store>/<name>.md`.
fn is_store_item(rel: &str) -> bool {
    let mut parts = rel.rsplit('/');
    let name = parts.next().unwrap_or_default();
    let store = parts.next().unwrap_or_default();
    name.len() > ".md".len() && name.ends_with(".md") && !store.is_empty() && parts.next() == Some(".ai")
}

fn class_of(rel: &str) -> Option<(&'static str, &'static str)> {
    if is_store_item(rel) { Some(("ticket", "md")) } else { classify(rel).map(|class| (class.kind, class.lang)) }
}

/// The file at `rel`, or `None` when it is not one the index holds.
pub fn describe(root: &str, rel: &str) -> Option<File> {
    let (kind, lang) = class_of(rel)?;
    let abs = join(&[root, rel]);
    let meta = local_files::metadata(&abs).ok().filter(|meta| meta.is_file() && meta.len() <= MAX_BYTES)?;
    Some(File { rel: rel.to_string(), abs, kind: kind.to_string(), lang: lang.to_string(), mtime: mtime_ms(&meta), size: meta.len() })
}

fn entries(dir: &str) -> Vec<(String, FileType)> {
    let Ok(entries) = local_files::entries(dir) else { return Vec::new() };
    entries.filter_map(|entry| Some((entry.file_name().to_string_lossy().into_owned(), entry.file_type().ok()?))).collect()
}

fn walk(dir: &str, rel: &str, out: &mut Vec<String>) {
    for (name, kind) in entries(dir) {
        let child = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        if kind.is_file() {
            out.push(child);
        } else if kind.is_dir() && !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_str()) {
            let dir = join(&[dir, &name]);
            // Another repo is indexed only as a framework of this one.
            if !exists(&join(&[&dir, ".git"])) {
                walk(&dir, &child, out);
            }
        }
    }
}

/// The work-store items of a root, read directly: its `.ai` may be a link git does not follow.
pub fn store_items(root: &Root) -> Vec<String> {
    let items = |store: &&str| {
        let names = entries(&join(&[&root.dir, ".ai", store])).into_iter().map(|(name, _)| name).filter(|name| name.ends_with(".md"));
        names.map(|name| format!("{}.ai/{store}/{name}", root.prefix)).collect::<Vec<_>>()
    };
    STORES.iter().flat_map(items).collect()
}

/// The configs and the session file directly in a root's `.ai`: searched, though no items.
pub fn store_files(root: &Root) -> Vec<String> {
    let searched = |name: &str| name == SESSION_FILE || classify(name).is_some_and(|class| class.kind == "config");
    let files = entries(&join(&[&root.dir, ".ai"])).into_iter().filter(|(name, kind)| kind.is_file() && searched(name));
    files.map(|(name, _)| format!("{}.ai/{name}", root.prefix)).collect()
}

/// Every path of a root, indexed or not.
fn universe(root: &Root, env: &Env) -> Vec<String> {
    let listed = output_text(&root.dir, &["ls-files", "-t", "-co", "--exclude-standard", "-z"], env);
    let code: Vec<String> = match listed {
        // Each entry is a tag, a space and the path.
        Some(out) => {
            let kept = |entry: &&str| !entry.is_empty() && !entry.strip_prefix(UNTRACKED).is_some_and(is_scratch);
            out.split('\0').filter(kept).map(|entry| entry.get(UNTRACKED.len()..).unwrap_or_default().to_string()).collect()
        }
        None => {
            let mut out = Vec::new();
            walk(&root.dir, "", &mut out);
            out
        }
    };
    code.into_iter().map(|path| format!("{}{path}", root.prefix)).chain(store_items(root)).chain(store_files(root)).collect()
}

/// Every file the index holds.
pub fn list(root: &str, roots: &[Root], env: &Env) -> Vec<File> {
    let mut seen = HashSet::new();
    let paths: Vec<String> = roots.iter().flat_map(|of| universe(of, env)).filter(|rel| seen.insert(rel.clone())).collect();
    parallel::map(&paths, |rel| describe(root, rel)).into_iter().flatten().collect()
}

/// True for bytes that hold no NUL near their start.
pub fn is_text(bytes: &[u8]) -> bool {
    !bytes.iter().take(PROBE_BYTES as usize).any(|byte| *byte == 0)
}

/// [`is_text`] of a file, `None` for one that cannot be read.
pub fn is_text_file(path: &str) -> Option<bool> {
    use std::io::Read;
    let mut start = Vec::new();
    local_files::open(path).ok()?.take(PROBE_BYTES).read_to_end(&mut start).ok()?;
    Some(is_text(&start))
}

/// What the index leaves out on purpose: the text file types it does not read with their counts, most first, and the files
/// over its size cap. A type whose first file is binary is not listed.
pub fn left_out(ctx: &Ctx, root: &str) -> (Vec<(String, usize)>, Vec<String>) {
    let mut counts: HashMap<String, (usize, bool)> = HashMap::new();
    let all = roots(ctx, root).iter().flat_map(|of| universe(of, &ctx.env)).filter(|rel| !is_store_item(rel)).collect::<Vec<_>>();
    let (indexed, skipped): (Vec<String>, Vec<String>) = all.into_iter().partition(|rel| classify(rel).is_some());
    for rel in skipped {
        let name = rel.rsplit('/').next().unwrap_or_default();
        let extension = name.rsplit_once('.').map_or_else(|| NO_EXTENSION.to_string(), |(_, ext)| format!(".{}", ext.to_lowercase()));
        counts.entry(extension).or_insert_with(|| (0, is_text_file(&join(&[root, &rel])).unwrap_or(false))).0 += 1;
    }
    let is_over = parallel::map(&indexed, |rel| local_files::metadata(&join(&[root, rel])).is_ok_and(|meta| meta.len() > MAX_BYTES));
    let too_large = indexed.into_iter().zip(is_over).filter(|(_, over)| *over).map(|(rel, _)| rel).collect();
    let mut types: Vec<(String, usize)> = counts.into_iter().filter(|(_, (_, text))| *text).map(|(ext, (n, _))| (ext, n)).collect();
    types.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| locale_compare(&a.0, &b.0)));
    (types, too_large)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_of_a_work_store_is_told_from_a_file_beside_it() {
        assert!(is_store_item(".ai/tickets/A-1.md") && is_store_item("sub/.ai/notes/N.md"));
        assert!(!is_store_item(".ai/SESSION.md") && !is_store_item(".ai/tickets/archive/A-1.md") && !is_store_item("x.ai/tickets/a.md"));
    }
}
