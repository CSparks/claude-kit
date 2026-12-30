//! The files the Rust paths of a file mean (scripts/code-graph-rust.mjs): `mod x;`, `crate::`, `self::`, `super::`, a child
//! module named bare, and other crates as Cargo names them. A path is followed through module files as far as they go. A name
//! left over that a `pub use` there gives on adds what it stands for, one step deep.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use kit_base::local_path::LocalPath;
use kit_store::js::regex;
use regex::Regex;

use crate::crates::{dir_of, plain, under, Crates};
use crate::extract::{File, RUST};

const ROOT_NAMES: [&str; 3] = ["lib.rs", "main.rs", "build.rs"];
/// The files of a crate that are programs of their own.
static ROOT_FILE: LazyLock<Regex> = LazyLock::new(|| regex(r"^(?:tests|examples|benches|src/bin)/[^/]+\.rs$"));
/// How the import of a module in a file of its own is written.
const MODULE: &str = "mod ";

fn name_of(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

pub struct Resolver<'a> {
    files: HashMap<&'a str, &'a File>,
    crates: Crates,
    /// The file of each module a file declares.
    declared: HashMap<&'a str, HashMap<&'a str, &'a str>>,
    parents: HashMap<&'a str, &'a str>,
}

impl<'a> Resolver<'a> {
    /// `files` in the order of their paths.
    pub fn new(root: &LocalPath, files: &'a [File]) -> Resolver<'a> {
        let by_path: HashMap<&str, &File> = files.iter().map(|file| (file.path.as_str(), file)).collect();
        let rust: Vec<&File> = files.iter().filter(|file| file.lang == RUST).collect();
        let paths: Vec<&str> = rust.iter().map(|file| file.path.as_str()).collect();
        let crates = Crates::read(root, &paths, &|rel| by_path.contains_key(rel));
        let mut resolver = Resolver { files: by_path, crates, declared: HashMap::new(), parents: HashMap::new() };
        for file in rust {
            let from = file.path.as_str();
            for spec in file.imports.iter().filter_map(|spec| spec.strip_prefix(MODULE)) {
                let (name, path) = spec.split_once(" @").map_or((spec, None), |(name, path)| (name, Some(path)));
                let target = path.map_or_else(|| resolver.usual_child(from, name), |path| resolver.known(&plain(&under(dir_of(from), path))));
                let Some(target) = target else { continue };
                resolver.declared.entry(from).or_default().insert(name, target);
                resolver.parents.entry(target).or_insert(from);
            }
        }
        resolver
    }

    fn known(&self, rel: &str) -> Option<&'a str> {
        self.files.get_key_value(rel).map(|(path, _)| *path)
    }

    fn is_root(&self, rel: &str) -> bool {
        let in_crate = |dir: &str| if dir.is_empty() { ROOT_FILE.is_match(rel) } else { ROOT_FILE.is_match(&rel[dir.len() + 1..]) };
        ROOT_NAMES.contains(&name_of(rel)) || self.crates.around(rel).is_some_and(|(dir, _)| in_crate(dir))
    }

    /// The file a module declared in `rel` has when nothing else is said.
    fn usual_child(&self, rel: &str, name: &str) -> Option<&'a str> {
        let base = name_of(rel);
        let is_own_folder = base == "mod.rs" || self.is_root(rel);
        let dir = if is_own_folder { dir_of(rel).to_string() } else { under(dir_of(rel), base.strip_suffix(".rs").unwrap_or(base)) };
        self.known(&under(&dir, &format!("{name}.rs"))).or_else(|| self.known(&under(&dir, &format!("{name}/mod.rs"))))
    }

    fn child(&self, rel: &str, name: &str) -> Option<&'a str> {
        self.declared.get(rel).and_then(|of| of.get(name)).copied().or_else(|| self.usual_child(rel, name))
    }

    fn parent(&self, rel: &str) -> Option<&'a str> {
        if let Some(parent) = self.parents.get(rel) {
            return Some(parent);
        }
        if self.is_root(rel) {
            return None;
        }
        let dir = if name_of(rel) == "mod.rs" { dir_of(dir_of(rel)) } else { dir_of(rel) };
        let owners = [format!("{dir}.rs"), under(dir, "mod.rs"), under(dir, "lib.rs"), under(dir, "main.rs")];
        owners.iter().filter(|owner| *owner != rel).find_map(|owner| self.known(owner))
    }

    fn crate_root(&self, rel: &'a str) -> Option<&'a str> {
        let (mut top, mut seen) = (rel, HashSet::from([rel]));
        while let Some(up) = self.parent(top).filter(|up| seen.insert(up)) {
            top = up;
        }
        if self.is_root(top) {
            return Some(top);
        }
        let (dir, manifest) = self.crates.around(rel)?;
        let library = manifest.lib_path.as_deref().unwrap_or("src/lib.rs");
        [library, "src/main.rs"].into_iter().find_map(|file| self.known(&plain(&under(dir, file))))
    }

    /// The files the name `name` of the module file `file` stands for by a `pub use`.
    fn reexported(&self, file: &'a str, name: &str) -> Vec<&'a str> {
        let mut out = Vec::new();
        let given_on = self.files.get(file).and_then(|file| file.rust.as_ref()).map_or(&[][..], |(_, reexports)| reexports);
        for given in given_on {
            if given.name == name {
                out.extend(self.resolve(file, &given.spec, false));
            } else if given.name == "*" {
                let Some(module) = self.resolve(file, &given.spec, false).pop() else { continue };
                let defines = || Some(module).filter(|module| self.files.get(module).is_some_and(|file| file.defines(name)));
                out.extend(self.child(module, name).or_else(defines));
            }
        }
        out
    }

    /// The file a path starts from, and how many of its names lead there.
    fn start(&self, from: &'a str, names: &[&str], only_crates: bool) -> (Option<&'a str>, usize) {
        match names[0] {
            "crate" => (self.crate_root(from), 1),
            "self" => (Some(from), 1),
            "super" => {
                let ups = names.iter().take_while(|name| **name == "super").count();
                ((0..ups).try_fold(from, |at, _| self.parent(at)), ups)
            }
            first if !only_crates && self.child(from, first).is_some() => (Some(from), 0),
            first => (self.crates.named(from, first, &|rel| self.files.contains_key(rel)).and_then(|file| self.known(&file)), 1),
        }
    }

    /// The files `spec` means in the file `from`, never `from` itself.
    pub fn resolve(&self, from: &'a str, spec: &str, follow: bool) -> Vec<&'a str> {
        if let Some(module) = spec.strip_prefix(MODULE) {
            let name = module.split(' ').next().unwrap_or(module);
            return self.declared.get(from).and_then(|of| of.get(name)).copied().into_iter().collect();
        }
        let names: Vec<&str> = spec.split("::").filter(|name| !name.is_empty() && *name != "*").collect();
        if names.is_empty() {
            return Vec::new();
        }
        let (Some(mut at), taken) = self.start(from, &names, spec.starts_with("::")) else { return Vec::new() };
        let mut more = Vec::new();
        for name in &names[taken..] {
            match self.child(at, name) {
                Some(child) => at = child,
                None => {
                    if follow {
                        more = self.reexported(at, name);
                    }
                    break;
                }
            }
        }
        let mut found = Vec::new();
        for file in std::iter::once(at).chain(more) {
            if file != from && !found.contains(&file) {
                found.push(file);
            }
        }
        found
    }
}

/// Does the import stay in the crate of its file, so that nothing outside is meant when no file is found.
pub fn is_in_crate(spec: &str) -> bool {
    let first = spec.split("::").next().unwrap_or(spec);
    spec.starts_with(MODULE) || ["crate", "self", "super"].contains(&first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::read;

    #[test]
    fn a_path_leads_to_the_file_it_means() {
        let files = [
            read("src/a.rs", "pub use crate::b::Thing;\nmod inner;"),
            read("src/a/inner.rs", "use super::super::b;"),
            read("src/b/mod.rs", "pub struct Thing;\npub use self::c::*;\nmod c;"),
            read("src/b/c.rs", "pub fn deep() {}"),
            read("src/lib.rs", "mod a; mod b;"),
        ];
        let nowhere = std::env::temp_dir().join("kit-graph-nowhere");
        let resolver = Resolver::new(&LocalPath::full(&nowhere.to_string_lossy()).unwrap(), &files);
        assert_eq!(resolver.resolve("src/a.rs", "crate::b::Thing", true), ["src/b/mod.rs"]);
        assert_eq!(resolver.resolve("src/lib.rs", "a::Thing", true), ["src/a.rs", "src/b/mod.rs"]);
        assert_eq!(resolver.resolve("src/a/inner.rs", "super::super::b::deep", true), ["src/b/mod.rs", "src/b/c.rs"]);
        assert_eq!(resolver.resolve("src/lib.rs", "mod a", true), ["src/a.rs"]);
        assert!(resolver.resolve("src/lib.rs", "std::fs", true).is_empty());
    }
}
