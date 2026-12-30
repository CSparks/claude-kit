//! Which crate a Rust file belongs to, and which file a crate's name means there (scripts/code-graph-cargo.mjs).
//!
//! The `path` of a dependency decides first, a `workspace = true` one by the nearest workspace manifest that names it; else
//! the package or `[lib]` name among the crates of the graph. Only manifests above a file of the graph are read, so a `path`
//! never makes this open a folder outside it.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::local_path::LocalPath;
use kit_store::js::regex;
use regex::Regex;

const LIBRARY: &str = "src/lib.rs";
const MANIFEST: &str = "Cargo.toml";

static SECTION: LazyLock<Regex> = LazyLock::new(|| regex(r"^\[\[?([^\]]+)\]\]?$"));
static DEPENDENCIES: LazyLock<Regex> = LazyLock::new(|| regex(r"(?:^|\.)(?:dev-|build-)?dependencies(?:\.([\w-]+))?$"));
static FIELD: LazyLock<Regex> = LazyLock::new(|| regex(r#"\b(path|package)\s*=\s*"([^"]*)""#));
static OF_WORKSPACE: LazyLock<Regex> = LazyLock::new(|| regex(r"\bworkspace\s*=\s*true\b"));
static TEXT_VALUE: LazyLock<Regex> = LazyLock::new(|| regex(r#"^([\w-]+)\s*=\s*"([^"]*)""#));
static TABLE_VALUE: LazyLock<Regex> = LazyLock::new(|| regex(r"^([\w-]+)\s*=\s*\{(.*)\}"));
static COMMENT: LazyLock<Regex> = LazyLock::new(|| regex(r"\s#.*$"));

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Dependency {
    path: Option<String>,
    package: Option<String>,
    of_workspace: bool,
}

impl Dependency {
    fn fill(&mut self, body: &str) {
        for field in FIELD.captures_iter(body) {
            let value = Some(field[2].to_string());
            if &field[1] == "path" { self.path = value } else { self.package = value }
        }
        self.of_workspace |= OF_WORKSPACE.is_match(body);
    }
}

#[derive(Debug, Default)]
pub struct Manifest {
    name: Option<String>,
    lib_name: Option<String>,
    pub lib_path: Option<String>,
    is_workspace: bool,
    dependencies: HashMap<String, Dependency>,
}

fn ident(name: &str) -> String {
    name.replace('-', "_")
}

fn manifest(text: &str) -> Manifest {
    let mut out = Manifest::default();
    let mut section = String::new();
    for raw in text.lines() {
        let line = COMMENT.replace(raw, "");
        let line = line.trim();
        if let Some(found) = SECTION.captures(line) {
            section = found[1].trim().to_string();
            out.is_workspace |= section == "workspace" || section.starts_with("workspace.");
            continue;
        }
        if let Some(found) = TEXT_VALUE.captures(line) {
            let value = Some(found[2].to_string());
            match (section.as_str(), &found[1]) {
                ("package", "name") => out.name = value,
                ("lib", "name") => out.lib_name = value,
                ("lib", "path") => out.lib_path = value,
                _ => {}
            }
        }
        let Some(table) = DEPENDENCIES.captures(&section) else { continue };
        if let Some(alias) = table.get(1) {
            out.dependencies.entry(ident(alias.as_str())).or_default().fill(line);
        } else if let Some(entry) = TABLE_VALUE.captures(line) {
            out.dependencies.entry(ident(&entry[1])).or_default().fill(&entry[2]);
        }
    }
    out
}

pub fn dir_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(dir, _)| dir)
}

pub fn under(dir: &str, rel: &str) -> String {
    if dir.is_empty() { rel.to_string() } else { format!("{dir}/{rel}") }
}

/// A path without `.`, `..` and a last `/`; the root is "".
pub fn plain(path: &str) -> String {
    let path = jspath::normalize(Style::Posix, path);
    if path == "." { String::new() } else { path.trim_end_matches('/').to_string() }
}

/// `dir` and every folder above it to the root.
fn up_from(dir: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(dir), |dir| (!dir.is_empty()).then(|| dir_of(dir)))
}

pub struct Crates {
    /// By folder; `None` where there is no manifest.
    manifests: HashMap<String, Option<Manifest>>,
    /// The library file each crate name means.
    by_name: HashMap<String, String>,
}

impl Crates {
    /// The crates around the Rust files `rust`, given in order. `has` tells a file of the graph.
    pub fn read(root: &LocalPath, rust: &[&str], has: &dyn Fn(&str) -> bool) -> Crates {
        let mut crates = Crates { manifests: HashMap::new(), by_name: HashMap::new() };
        let mut named: Vec<String> = Vec::new();
        let mut seen = HashSet::new();
        for dir in rust.iter().map(|rel| dir_of(rel)).filter(|dir| seen.insert(*dir)) {
            for dir in up_from(dir) {
                if !crates.manifests.contains_key(dir) {
                    let read = root.join(&under(dir, MANIFEST)).and_then(|file| file.read().ok());
                    let read = read.map(|bytes| manifest(&String::from_utf8_lossy(&bytes)));
                    if read.as_ref().is_some_and(|read| read.name.is_some()) {
                        named.push(dir.to_string());
                    }
                    crates.manifests.insert(dir.to_string(), read);
                }
            }
        }
        for dir in named {
            let (Some(library), Some(manifest)) = (crates.library(&dir, has), crates.at(&dir)) else { continue };
            let names: Vec<String> = [&manifest.name, &manifest.lib_name].into_iter().flatten().map(|name| ident(name)).collect();
            crates.by_name.extend(names.into_iter().map(|name| (name, library.clone())));
        }
        crates
    }

    fn at(&self, dir: &str) -> Option<&Manifest> {
        self.manifests.get(dir)?.as_ref()
    }

    /// The folder of the crate that holds the file, with its manifest.
    pub fn around<'a>(&'a self, rel: &'a str) -> Option<(&'a str, &'a Manifest)> {
        up_from(dir_of(rel)).find_map(|dir| Some((dir, self.at(dir).filter(|manifest| manifest.name.is_some())?)))
    }

    fn library(&self, dir: &str, has: &dyn Fn(&str) -> bool) -> Option<String> {
        let manifest = self.at(dir).filter(|manifest| manifest.name.is_some())?;
        Some(plain(&under(dir, manifest.lib_path.as_deref().unwrap_or(LIBRARY)))).filter(|file| has(file))
    }

    /// The library file the crate name `name` means in the file `from`.
    pub fn named(&self, from: &str, name: &str, has: &dyn Fn(&str) -> bool) -> Option<String> {
        let (mut base, manifest) = self.around(from).map_or(("", None), |(dir, manifest)| (dir, Some(manifest)));
        let mut dependency = manifest.and_then(|manifest| manifest.dependencies.get(name).cloned());
        if let Some(own) = dependency.as_mut().filter(|own| own.of_workspace) {
            let shared = |dir| Some((dir, self.at(dir).filter(|manifest| manifest.is_workspace)?.dependencies.get(name)?));
            if let Some((dir, shared)) = up_from(base).find_map(shared) {
                *own = Dependency { package: own.package.clone().or_else(|| shared.package.clone()), ..shared.clone() };
                base = dir;
            }
        }
        let by_path = dependency.as_ref().and_then(|dependency| dependency.path.as_deref()).filter(|path| !path.is_empty());
        let package = dependency.as_ref().and_then(|dependency| dependency.package.as_deref()).map_or_else(|| name.to_string(), ident);
        by_path.and_then(|path| self.library(&plain(&under(base, path)), has)).or_else(|| self.by_name.get(&package).cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_tells_its_names_and_dependencies() {
        let read = manifest("[package]\nname = \"a-b\" # it\n[lib]\npath = \"x.rs\"\n[dependencies]\nc-d = { path = \"../c\", package = \"see\" }\ne = \"1\"\n[dev-dependencies.f]\nworkspace = true\n[workspace]\n");
        assert_eq!((read.name.as_deref(), read.lib_path.as_deref(), read.is_workspace), (Some("a-b"), Some("x.rs"), true));
        assert_eq!(read.dependencies["c_d"], Dependency { path: Some("../c".into()), package: Some("see".into()), of_workspace: false });
        assert!(read.dependencies["f"].of_workspace && !read.dependencies.contains_key("e"));
    }

    #[test]
    fn a_path_is_told_plainly() {
        assert_eq!([plain("a/../b/"), plain("."), plain("a/./b")], ["b", "", "a/b"]);
        assert_eq!(up_from("a/b").collect::<Vec<_>>(), ["a/b", "a", ""]);
    }
}
