//! The files a cargo build compiles, so a write into them while it runs can be refused
//! (scripts/broker/cargo-scope-dirs.mjs).

use kit_base::jspath::{self, Style};
use kit_base::Env;
use serde_json::{Map, Value};

use super::cargo_build_kinds::{built_kinds, Kinds};
use super::cargo_metadata_read::{read_metadata, workspace_args};

const CHAIN_SEPARATOR: &str = " -> ";
const ROOT_FILE_VIA: &str = "workspace root file of ";
const WHOLE_DIR_VIA: &str = "the whole workspace directory";
const ROOT_FILES: [&str; 5] = ["Cargo.toml", "Cargo.lock", ".cargo", "rust-toolchain", "rust-toolchain.toml"];
const NOT_COMPILED_KINDS: [&str; 4] = ["test", "bench", "example", "bin"];
const TARGET_DIR_KINDS: [&str; 3] = ["test", "bench", "example"];
const DEV_DEPENDENCY: &str = "dev";
pub const NOT_COMPILED_MARK: char = '!';
const BUILD_SCRIPT_KIND: &str = "custom-build";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub names: Vec<String>,
    pub workspace: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    /// Held paths; a `!` entry is a directory the build does not compile.
    pub scope: Vec<String>,
    /// Held path to the dependency chain that reaches it.
    pub via: Map<String, Value>,
    /// Why the hold is wider than the dependency closure, empty when it is not.
    pub reason: String,
    pub crates: usize,
    pub target_dir: String,
    pub build_dir: String,
    pub workspace_root: String,
}

fn slash(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

fn under(target: &str, held: &str) -> bool {
    let held = slash(held);
    target == held || target.starts_with(&format!("{held}/"))
}

/// The packages the command line names.
pub fn selection(args: &[String]) -> Selection {
    let mut names = Vec::new();
    let mut workspace = false;
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--" => break,
            "--workspace" | "--all" => workspace = true,
            "-p" | "--package" => names.push(rest.next().cloned().unwrap_or_default()),
            other => {
                if let Some(name) = other.strip_prefix("--package=").or_else(|| other.strip_prefix("-p=")) {
                    names.push(name.to_string());
                }
            }
        }
    }
    names.retain(|n| !n.is_empty());
    Selection { names, workspace }
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn by_id<'a>(meta: &'a Value, id: &str) -> Option<&'a Value> {
    list(meta, "packages").iter().rev().find(|p| text(p, "id") == id)
}

fn dirname(path: &str) -> String {
    jspath::dirname(Style::native(), path)
}

fn manifest_dir(pkg: &Value) -> String {
    dirname(text(pkg, "manifest_path"))
}

fn holds_cwd(pkg: &Value, cwd: &str) -> bool {
    under(&slash(cwd), &manifest_dir(pkg))
}

fn spec_name(spec: &str) -> &str {
    spec.rsplit('#').next().unwrap_or("").split('@').next().unwrap_or("")
}

fn members<'a>(meta: &'a Value, key: &str) -> Vec<&'a Value> {
    list(meta, key).iter().filter_map(Value::as_str).filter_map(|id| by_id(meta, id)).collect()
}

/// The packages a command line builds, and the reason when the selection cannot be resolved against the graph.
pub fn roots<'a>(meta: &'a Value, picked: &Selection, cwd: &str) -> (Vec<&'a Value>, String) {
    let all = members(meta, "workspace_members");
    if picked.workspace {
        return (all, String::new());
    }
    if !picked.names.is_empty() {
        let wanted: Vec<&str> = picked.names.iter().map(|n| spec_name(n)).collect();
        let found: Vec<&Value> = list(meta, "packages").iter().filter(|p| wanted.contains(&text(p, "name"))).collect();
        if wanted.iter().all(|n| found.iter().any(|p| text(p, "name") == *n)) {
            return (found, String::new());
        }
        // The word is not repeated: behind an alias it is the program's own, and records keep this text.
        let root = text(meta, "workspace_root");
        return (Vec::new(), format!("the command's -p is not a package of the dependency graph at {root}, so every workspace member is held"));
    }
    let mut here: Vec<&Value> = all.iter().copied().filter(|m| holds_cwd(m, cwd)).collect();
    here.sort_by_key(|p| std::cmp::Reverse(manifest_dir(p).encode_utf16().count()));
    if let Some(first) = here.first() {
        return (vec![first], String::new());
    }
    let defaults = members(meta, "workspace_default_members");
    (if defaults.is_empty() { all } else { defaults }, String::new())
}

fn is_dev_only(dep: &Value) -> bool {
    let kinds = list(dep, "dep_kinds");
    !kinds.is_empty() && kinds.iter().all(|k| k.get("kind").and_then(Value::as_str) == Some(DEV_DEPENDENCY))
}

type Parents = Vec<(String, Option<String>)>;

/// Breadth first from the built packages: each local package reached, with the parent that first reached it. A dev edge is
/// followed only out of a built package, and only when a test, bench or example is built.
fn closure(meta: &Value, start: &[String], builds_tests: bool) -> Parents {
    let nodes = meta.get("resolve").map_or(&[][..], |r| list(r, "nodes"));
    let mut parents: Parents = Vec::new();
    let mut queue: Vec<(String, Option<String>)> = start.iter().map(|id| (id.clone(), None)).collect();
    let mut i = 0;
    while i < queue.len() {
        let (id, from) = queue[i].clone();
        i += 1;
        if parents.iter().any(|(seen, _)| *seen == id) {
            continue;
        }
        let Some(pkg) = by_id(meta, &id) else { continue };
        if pkg.get("source").is_some_and(|s| !s.is_null() && s.as_str() != Some("")) {
            continue;
        }
        parents.push((id.clone(), from));
        let follows_dev = builds_tests && start.contains(&id);
        if let Some(node) = nodes.iter().rev().find(|n| text(n, "id") == id) {
            for dep in list(node, "deps") {
                if follows_dev || !is_dev_only(dep) {
                    queue.push((text(dep, "pkg").to_string(), Some(id.clone())));
                }
            }
        }
    }
    parents
}

fn resolve_marked(cwd: &str, path: &str) -> String {
    match path.strip_prefix(NOT_COMPILED_MARK) {
        Some(rest) => format!("{NOT_COMPILED_MARK}{}", jspath::resolve(Style::native(), cwd, &[rest])),
        None => jspath::resolve(Style::native(), cwd, &[path]),
    }
}

fn kind_names(target: &Value) -> Vec<&str> {
    list(target, "kind").iter().filter_map(Value::as_str).collect()
}

/// A built package holds its whole directory except the directories of the target kinds the command does not compile.
fn built_inputs(pkg: &Value, kinds: &Kinds) -> Vec<String> {
    let dir = manifest_dir(pkg);
    let targets = list(pkg, "targets");
    let skipped: Vec<bool> = targets
        .iter()
        .map(|t| {
            let names = kind_names(t);
            !names.is_empty() && names.iter().all(|k| TARGET_DIR_KINDS.contains(k) && !kinds.has(k))
        })
        .collect();
    let compiled: Vec<String> = targets.iter().zip(&skipped).filter(|(_, &s)| !s).map(|(t, _)| slash(&dirname(text(t, "src_path")))).collect();
    let mut out = vec![dir.clone()];
    for (target, _) in targets.iter().zip(&skipped).filter(|(_, &s)| s) {
        let d = dirname(text(target, "src_path"));
        let held = slash(&d);
        if held != slash(&dir) && !compiled.iter().any(|c| *c == held || c.starts_with(&format!("{held}/"))) {
            let marked = format!("{NOT_COMPILED_MARK}{d}");
            if !out.contains(&marked) {
                out.push(marked);
            }
        }
    }
    out
}

/// A dependency of a built package compiles as a library: its manifest, build script and library source directories.
fn dependency_inputs(pkg: &Value) -> Vec<String> {
    let dir = manifest_dir(pkg);
    let sources: Vec<String> = list(pkg, "targets")
        .iter()
        .filter(|t| !kind_names(t).iter().all(|k| NOT_COMPILED_KINDS.contains(k)))
        .map(|t| {
            let src = text(t, "src_path");
            if kind_names(t).contains(&BUILD_SCRIPT_KIND) { src.to_string() } else { dirname(src) }
        })
        .collect();
    if sources.iter().any(|s| slash(s) == slash(&dir)) {
        return vec![dir];
    }
    let mut out = vec![text(pkg, "manifest_path").to_string()];
    out.extend(sources);
    out
}

fn push_once(out: &mut Vec<String>, path: String) {
    if !out.contains(&path) {
        out.push(path);
    }
}

/// The library names of the packages from outside the workspace that the selected packages reach.
pub(crate) fn dependency_libs(meta: &Value, picked: &Selection, cwd: &str, kinds: &Kinds) -> Vec<String> {
    let (chosen, _) = roots(meta, picked, cwd);
    let start: Vec<&str> = chosen.iter().map(|p| text(p, "id")).collect();
    let builds_tests = kinds.has("test") || kinds.has("bench") || kinds.has("example");
    let nodes = meta.get("resolve").map_or(&[][..], |r| list(r, "nodes"));
    let mut queue = start.clone();
    let mut names = Vec::new();
    let mut i = 0;
    while i < queue.len() {
        let id = queue[i];
        i += 1;
        let follows_dev = builds_tests && start.contains(&id);
        if let Some(node) = nodes.iter().find(|n| text(n, "id") == id) {
            for dep in list(node, "deps").iter().filter(|dep| follows_dev || !is_dev_only(dep)) {
                let next = text(dep, "pkg");
                if !queue.contains(&next) {
                    queue.push(next);
                }
            }
        }
        let Some(pkg) = by_id(meta, id).filter(|pkg| !text(pkg, "source").is_empty()) else { continue };
        let library = list(pkg, "targets").iter().find(|t| kind_names(t).iter().any(|k| !NOT_COMPILED_KINDS.contains(k) && *k != BUILD_SCRIPT_KIND));
        if let Some(library) = library {
            names.push(text(library, "name").replace('-', "_"));
        }
    }
    names
}

/// The scope of an already read metadata document; an error when it is not one.
pub fn scope_of(meta: &Value, picked: &Selection, cwd: &str, kinds: &Kinds) -> Result<Scope, String> {
    if !meta.get("packages").is_some_and(Value::is_array) || !meta.get("workspace_members").is_some_and(Value::is_array) {
        return Err("the metadata document has no packages or workspace_members".to_string());
    }
    let (chosen, reason) = roots(meta, picked, cwd);
    let start: Vec<String> = if chosen.is_empty() {
        list(meta, "workspace_members").iter().filter_map(Value::as_str).map(str::to_string).collect()
    } else {
        chosen.iter().map(|p| text(p, "id").to_string()).collect()
    };
    let builds_tests = kinds.has("test") || kinds.has("bench") || kinds.has("example");
    let parents = closure(meta, &start, builds_tests);
    let name_of = |id: &str| by_id(meta, id).map_or("", |p| text(p, "name")).to_string();
    let chain_of = |id: &str| {
        let mut names = Vec::new();
        let mut at = Some(id.to_string());
        while let Some(id) = at {
            names.insert(0, name_of(&id));
            at = parents.iter().find(|(seen, _)| *seen == id).and_then(|(_, from)| from.clone());
        }
        names.join(CHAIN_SEPARATOR)
    };
    let mut via = Map::new();
    let mut scope = Vec::new();
    for (id, _) in &parents {
        let Some(pkg) = by_id(meta, id) else { continue };
        let inputs = if start.contains(id) { built_inputs(pkg, kinds) } else { dependency_inputs(pkg) };
        for path in inputs.iter().map(|p| resolve_marked(cwd, p)) {
            if !path.starts_with(NOT_COMPILED_MARK) {
                via.insert(path.clone(), Value::from(chain_of(id)));
            }
            push_once(&mut scope, path);
        }
    }
    let built: Vec<String> = start.iter().map(|id| name_of(id)).collect();
    for file in ROOT_FILES {
        let path = jspath::resolve(Style::native(), cwd, &[&jspath::join(Style::native(), &[text(meta, "workspace_root"), file])]);
        via.insert(path.clone(), Value::from(format!("{ROOT_FILE_VIA}{}", built.join(", "))));
        push_once(&mut scope, path);
    }
    Ok(Scope { workspace_root: text(meta, "workspace_root").to_string(), scope, via, reason, crates: parents.len(), target_dir: text(meta, "target_directory").to_string(), build_dir: text(meta, "build_directory").to_string() })
}

/// The names of the crates a recorded scope was reached through; a root file or a whole directory names none.
pub fn held_crates(via: Option<&Value>) -> Vec<String> {
    let chains = via.and_then(Value::as_object).into_iter().flat_map(|via| via.values()).filter_map(Value::as_str);
    let names: std::collections::BTreeSet<&str> = chains
        .filter(|chain| !chain.starts_with(ROOT_FILE_VIA) && *chain != WHOLE_DIR_VIA)
        .filter_map(|chain| chain.rsplit(CHAIN_SEPARATOR).next())
        .collect();
    names.into_iter().map(str::to_string).collect()
}

/// The chain of the most specific held path covering `file`, or empty.
pub fn scope_via(file: &str, via: Option<&Value>) -> String {
    let Some(via) = via.and_then(Value::as_object) else { return String::new() };
    let target = slash(file);
    let mut covering: Vec<(&String, &Value)> = via.iter().filter(|(p, _)| under(&target, p)).collect();
    covering.sort_by_key(|(p, _)| std::cmp::Reverse(slash(p).encode_utf16().count()));
    covering.first().and_then(|(_, chain)| chain.as_str()).unwrap_or("").to_string()
}

/// Whether every held path covering `file` was reached through another crate, and none is the whole `package` folder, which
/// is held of a crate that is built itself. A round of several builds has the paths of each.
pub fn is_of_dependency(file: &str, package: &str, via: Option<&Value>) -> bool {
    let target = slash(file);
    let mut covering = via.and_then(Value::as_object).into_iter().flatten().filter(|(held, _)| under(&target, held)).peekable();
    let is_dependency = |(held, chain): (&String, &Value)| slash(held) != slash(package) && chain.as_str().is_some_and(|chain| chain.contains(CHAIN_SEPARATOR));
    covering.peek().is_some() && covering.all(is_dependency)
}

/// Whether a write to `file` lands in a recorded scope: held paths minus the `!` ones.
pub fn in_scope(file: &str, scope: &[&str]) -> bool {
    let target = slash(file);
    let held = scope.iter().filter(|s| !s.starts_with(NOT_COMPILED_MARK)).any(|s| under(&target, s));
    held && !scope.iter().filter_map(|s| s.strip_prefix(NOT_COMPILED_MARK)).any(|s| under(&target, s))
}

/// The scope of the build `args` starts in `cwd`; metadata that cannot be read holds the workspace directory whole.
pub fn compiled_scope(args: &[String], cwd: &str, cargo: &str, env: &Env) -> Scope {
    let at = workspace_args(args, cwd);
    let base = if at.manifest.is_empty() { at.cwd.clone() } else { dirname(&at.manifest) };
    let whole = jspath::resolve(Style::native(), cwd, &[&base]);
    let unread = |reason: String| {
        let mut via = Map::new();
        via.insert(whole.clone(), Value::from(WHOLE_DIR_VIA));
        Scope { workspace_root: String::new(), scope: vec![whole.clone()], via, reason, crates: 0, target_dir: String::new(), build_dir: String::new() }
    };
    match &*read_metadata(args, cwd, cargo, env) {
        Ok(meta) => scope_of(meta, &selection(args), &at.cwd, &built_kinds(args))
            .unwrap_or_else(|error| unread(format!("scope computation failed in {}: {error}", at.cwd))),
        Err(reason) => unread(reason.clone()),
    }
}
