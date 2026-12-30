//! The files of a repo with what each defines, calls and imports, and the questions about them (scripts/code-graph.mjs).

use std::collections::{BTreeMap, HashMap};
use std::fs::Metadata;
use std::io;
use std::sync::{LazyLock, OnceLock};

use kit_base::file_memo::stamp_from;
use kit_base::jspath::slashed;
use kit_base::local_path::LocalPath;
use kit_base::Env;
use kit_q::ctx::Ctx;
use kit_q::index::parallel;
use kit_q::index::texts::Texts;
use kit_store::command::file_error;
use kit_store::js::regex;
use kit_store::tickets::js_text::locale_compare;
use regex::Regex;
use serde_json::{json, Map, Value};

use crate::crates::{dir_of, plain, under};
use crate::extract::{extensions, read, File, Symbol, RUST};
use crate::memory::{Files, MEMORY};
use crate::resolve::{is_in_crate, Resolver};
use crate::sources::{sources, Sources};
use crate::stored::{is_settled, Kept, Stored};

/// A project of so few files is read faster than the search index is opened or its kept files are loaded.
const FEW: usize = 50;
const UNREADABLE: &str = "unreadable";
/// The names of the files an application starts from.
const ENTRY_NAMES: [&str; 7] = ["index.html", "main.ts", "main.tsx", "main.js", "main.jsx", "index.tsx", "index.jsx"];
static ENTRY_CONFIG: LazyLock<Regex> = LazyLock::new(|| regex(r"(?:^|/)(?:vite|webpack|rollup|rspack|esbuild|next)\.config\.[mc]?[jt]s$"));

/// One file that names another, or something outside the repo.
#[derive(Clone, Debug)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub kind: &'static str,
    pub external: bool,
}

/// A file that is listed and cannot be read, and why.
pub struct Stale {
    pub path: String,
    pub reason: String,
}

impl Stale {
    pub fn json(&self) -> Value {
        json!({ "path": self.path, "reason": self.reason })
    }
}

pub struct Graph {
    root: LocalPath,
    /// In the order of their paths.
    pub files: Vec<File>,
    pub stale: Vec<Stale>,
    listed: Sources,
}

/// The code Node names the failure of a file call with.
fn reason(why: &io::Error, path: &str) -> String {
    let told = file_error(why, "open", path);
    let code = told.split(':').next().filter(|code| code.len() > 1 && code.starts_with('E'));
    code.unwrap_or(UNREADABLE).to_string()
}

fn top_folder(path: &str) -> &str {
    path.split_once('/').map_or("", |(top, _)| top)
}

/// The file a relative import of `from` means: as written, with an extension, or the `index` of a folder.
fn relative_import(from: &str, spec: &str, files: &HashMap<&str, usize>) -> Option<String> {
    let base = plain(&under(dir_of(from), spec).replace('\\', "/"));
    let named = extensions().filter(|_| !base.is_empty()).map(|extension| format!("{base}{extension}"));
    let index = extensions().map(|extension| under(&base, &format!("index{extension}")));
    std::iter::once(base.clone()).chain(named).chain(index).find(|path| files.contains_key(path.as_str()))
}

fn importers(edges: &[Edge], path: &str) -> Vec<String> {
    edges.iter().filter(|edge| edge.to == path).map(|edge| edge.from.clone()).collect()
}

fn rust_edges(file: &File, resolver: &Resolver) -> Vec<Edge> {
    let from = file.path.as_str();
    let edge = |to: &str, kind: &'static str, external: bool| Edge { from: from.to_string(), to: to.to_string(), kind, external };
    let mut edges: BTreeMap<String, Edge> = BTreeMap::new();
    for spec in &file.imports {
        let targets = resolver.resolve(from, spec, true);
        if targets.is_empty() && !is_in_crate(spec) {
            edges.insert(spec.clone(), edge(spec, "import", true));
        }
        edges.extend(targets.into_iter().map(|to| (to.to_string(), edge(to, "import", false))));
    }
    for spec in file.rust.iter().flat_map(|(paths, _)| paths) {
        for to in resolver.resolve(from, spec, true) {
            edges.entry(to.to_string()).or_insert_with(|| edge(to, "path", false));
        }
    }
    edges.into_values().collect()
}

/// The text of a file, from the search index where that holds it as it is now, for a disk can take long to open many files.
fn text_of(path: &str, full: &LocalPath, meta: Option<&Metadata>, index: Option<&Texts>) -> io::Result<String> {
    let settled = meta.filter(|meta| stamp_from(meta).is_some_and(|stamp| is_settled(&stamp)));
    let indexed = settled.and_then(|meta| index?.get(path, meta));
    indexed.map_or_else(|| full.read().map(|bytes| String::from_utf8_lossy(&bytes).into_owned()), Ok)
}

/// Brings `known` level with the files at `paths` and gives what each says, or why it cannot be read.
fn read_all(paths: &[String], root: &LocalPath, env: &Env, known: &mut Files) -> (Vec<File>, Vec<Stale>) {
    let stored = Stored::of(root.as_str(), env);
    let index = OnceLock::new();
    let index = || if paths.len() > FEW { index.get_or_init(|| Texts::of(root.as_str(), env)).as_ref() } else { None };
    if known.is_empty() && paths.len() > FEW {
        *known = stored.load();
    }
    let one = |path: &String| {
        let gone = |reason: String| Stale { path: path.clone(), reason };
        let full = root.join(path).ok_or_else(|| gone(UNREADABLE.to_string()))?;
        let meta = full.metadata().ok();
        let read_text = || text_of(path, &full, meta.as_ref(), index());
        Kept::now(known.get(path), meta.as_ref().and_then(stamp_from), read_text, |text| read(path, text)).map_err(|why| gone(reason(&why, full.as_str())))
    };
    let found = parallel::map_behind(paths, one);
    let (mut files, mut stale, mut new) = (Vec::new(), Vec::new(), 0);
    known.clear();
    for (path, found) in paths.iter().zip(found) {
        match found {
            Ok((kept, was_read)) => {
                new += usize::from(was_read);
                files.push(kept.file.clone());
                known.insert(path.clone(), kept);
            }
            Err(gone) => stale.push(gone),
        }
    }
    stored.save(known, new);
    (files, stale)
}

impl Graph {
    /// The graph of the files as they are at `now_ms`.
    pub fn build(ctx: &Ctx, root: &LocalPath, with_legacy: bool, now_ms: i64) -> Graph {
        let listed = sources(ctx, root, with_legacy);
        let (mut files, mut stale) = MEMORY.with(root.as_str(), now_ms, |known| read_all(&listed.code, root, &ctx.env, known));
        files.sort_by(|a, b| locale_compare(&a.path, &b.path));
        stale.sort_by(|a, b| locale_compare(&a.path, &b.path));
        Graph { root: root.clone(), files, stale, listed }
    }

    /// The root with `/`.
    pub fn place(&self) -> String {
        slashed(self.root.as_str())
    }

    pub fn is_precise(&self) -> bool {
        self.files.iter().any(|file| file.precise)
    }

    pub fn coverage(&self) -> Value {
        let mut languages: Map<String, Value> = Map::new();
        for file in &self.files {
            let count = languages.get(&file.lang).and_then(Value::as_u64).unwrap_or(0);
            languages.insert(file.lang.clone(), Value::from(count + 1));
        }
        json!({ "files": self.files.len(), "jsts": languages.get("js").cloned().unwrap_or_else(|| Value::from(0)), "langs": languages })
    }

    /// What every file imports, in the order of the two ends.
    pub fn edges(&self) -> Vec<Edge> {
        let resolver = Resolver::new(&self.root, &self.files);
        let paths: HashMap<&str, usize> = self.files.iter().enumerate().map(|(at, file)| (file.path.as_str(), at)).collect();
        let of_file = |file: &File| -> Vec<Edge> {
            let edge = |spec: &String| {
                let to = spec.starts_with('.').then(|| relative_import(&file.path, spec, &paths)).flatten();
                Edge { from: file.path.clone(), external: to.is_none(), to: to.unwrap_or_else(|| spec.clone()), kind: "import" }
            };
            file.imports.iter().map(edge).collect()
        };
        let all: Vec<usize> = (0..self.files.len()).collect();
        let found = parallel::map_behind(&all, |at| {
            let file = &self.files[*at];
            if file.lang == RUST { rust_edges(file, &resolver) } else { of_file(file) }
        });
        let mut edges: Vec<Edge> = found.into_iter().flatten().collect();
        edges.sort_by(|a, b| locale_compare(&a.from, &b.from).then_with(|| locale_compare(&a.to, &b.to)));
        edges
    }

    pub fn file(&self, path: &str) -> Option<&File> {
        self.files.iter().find(|file| file.path == path)
    }

    pub fn importers_of(&self, path: &str) -> Value {
        importers(&self.edges(), path).into()
    }

    pub fn defines(&self, name: &str) -> Value {
        self.files.iter().filter(|file| file.defines(name)).map(|file| file.path.as_str()).collect()
    }

    pub fn references_of(&self, name: &str) -> Value {
        self.files.iter().filter(|file| file.refs.iter().any(|called| called == name)).map(|file| file.path.as_str()).collect()
    }

    pub fn surface(&self, path: &str) -> Value {
        self.file(path).map_or_else(|| json!([]), |file| file.symbols.iter().map(Symbol::json).collect())
    }

    /// The files that define the same name, when there are two or more. One that no file outside its top folder imports is
    /// told as superseded when another is imported from outside.
    pub fn duplicate_defines(&self, name: &str) -> Value {
        let twins: Vec<&str> = self.files.iter().filter(|file| file.defines(name)).map(|file| file.path.as_str()).collect();
        if twins.len() < 2 {
            return json!([]);
        }
        let edges = self.edges();
        let mut rows: Vec<(bool, &str, Vec<String>, Vec<String>)> = Vec::new();
        for path in twins {
            let importers = importers(&edges, path);
            let outside: Vec<String> = importers.iter().filter(|from| top_folder(from) != top_folder(path)).cloned().collect();
            rows.push((outside.is_empty(), path, importers, outside));
        }
        let can_tell = rows.iter().any(|(_, _, _, outside)| !outside.is_empty());
        rows.iter_mut().for_each(|row| row.0 &= can_tell);
        rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| locale_compare(a.1, b.1)));
        rows.into_iter().map(|(superseded, path, importers, outside)| json!({ "path": path, "importers": importers, "externalImporters": outside, "superseded": superseded })).collect()
    }

    /// The files an application starts from, by top folder. More than one folder means more than one application.
    pub fn entry_points(&self) -> Value {
        let is_entry = |path: &&String| ENTRY_NAMES.contains(&path.rsplit('/').next().unwrap_or_default()) || ENTRY_CONFIG.is_match(path);
        let mut entries: Vec<&String> = self.listed.code.iter().chain(&self.listed.pages).filter(is_entry).collect();
        entries.sort();
        entries.dedup();
        let mut by_tree: Map<String, Value> = Map::new();
        for path in &entries {
            let top = Some(top_folder(path)).filter(|top| !top.is_empty()).unwrap_or(".");
            if let Some(paths) = by_tree.entry(top).or_insert_with(|| json!([])).as_array_mut() {
                paths.push(Value::from(path.as_str()));
            }
        }
        let is_many = by_tree.len() > 1;
        json!({ "entries": entries, "byTree": by_tree, "multiRoot": is_many })
    }

    pub fn json(&self, edges: &[Edge]) -> Value {
        let edges: Vec<Value> = edges.iter().map(|edge| json!({ "from": edge.from, "to": edge.to, "kind": edge.kind, "external": edge.external })).collect();
        let (files, stale): (Vec<Value>, Vec<Value>) = (self.files.iter().map(File::json).collect(), self.stale.iter().map(Stale::json).collect());
        json!({ "root": self.place(), "files": files, "edges": edges, "precise": self.is_precise(), "stale": stale, "coverage": self.coverage() })
    }
}
