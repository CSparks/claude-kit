//! The programs a published copy holds in its `bin/`. The tree that is published names them itself, so an uncommitted edit
//! decides nothing.

use std::collections::BTreeMap;
use std::fs;
use std::io;

use kit_base::Env;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::children::shown;
use crate::export::persist;
use crate::places::{exists, join};

/// The program names by the Cargo package that builds them.
const LIST: &str = "rust/published-programs.json";
/// The list of the kit this program was built from, for a tree older than the file.
const OWN_LIST: &str = include_str!("../../../published-programs.json");
const WORKSPACE: &str = "rust/Cargo.toml";
const BIN: &str = "bin";
/// In a published copy, the size each program was put there with.
const SIZES: &str = "program-sizes.json";
const DIGESTS: &str = "program-sha256.json";
const EXE: &str = std::env::consts::EXE_SUFFIX;

pub struct Programs {
    packages: Vec<String>,
    files: Vec<String>,
}

impl Programs {
    /// What the tree at `tree` names; nothing when it has no Rust workspace.
    pub fn of(tree: &str) -> Result<Programs, String> {
        let mut programs = Programs { packages: Vec::new(), files: Vec::new() };
        if !exists(&join(&[tree, WORKSPACE])) {
            return Ok(programs);
        }
        let file = join(&[tree, LIST]);
        let text = if exists(&file) { fs::read_to_string(&file).map_err(|why| format!("{file} cannot be read: {why}"))? } else { OWN_LIST.to_string() };
        let list: Map<String, Value> = serde_json::from_str(&text).map_err(|why| format!("{file} is no list of programs: {why}"))?;
        for (package, names) in list {
            let names = names.as_array().filter(|names| names.iter().all(Value::is_string)).ok_or_else(|| format!("{file} names no programs for {package}"))?;
            programs.files.extend(names.iter().filter_map(Value::as_str).map(|name| format!("{name}{EXE}")));
            programs.packages.push(package);
        }
        Ok(programs)
    }

    /// Old copies may lack manifests. An existing but invalid manifest requires repair.
    pub fn missing(&self, tree: &str) -> Vec<&str> {
        let sizes = manifest::<u64>(tree, SIZES);
        let digests = manifest::<String>(tree, DIGESTS);
        let is_whole = |file: &str| {
            let Some(size) = size_of(tree, file).filter(|size| *size > 0) else { return false };
            sizes.as_ref().is_none_or(|map| map.get(file) == Some(&size)) &&
                digests.as_ref().is_none_or(|map| map.get(file).is_some_and(|expected| digest(tree, file).is_ok_and(|actual| &actual == expected)))
        };
        self.files.iter().map(String::as_str).filter(|file| !is_whole(file)).collect()
    }

    /// Builds them in release from `tree` with `target_dir` as the build folder, and puts them in the `bin/` of `tree`. Cargo
    /// is started in `cwd`, whose settings are the ones it reads.
    pub fn build(&self, tree: &str, target_dir: &str, cwd: &str, env: &Env) -> Result<(), String> {
        if self.files.is_empty() {
            return Ok(());
        }
        let manifest = join(&[tree, WORKSPACE]);
        let mut args = vec!["build", "--locked", "--release", "--manifest-path", &manifest];
        args.extend(self.packages.iter().flat_map(|package| ["-p", package.as_str()]));
        let mut env = env.clone();
        env.set("CARGO_TARGET_DIR", target_dir);
        let failed = |why: String| format!("the release build of {} failed ({why})", self.packages.join(" and "));
        match shown("cargo", &args, cwd, &env) {
            Ok(0) => self.put(&join(&[target_dir, "release"]), tree, self.files.iter().map(String::as_str)),
            Ok(code) => Err(failed(format!("cargo build --locked ended with {code}. Check the Cargo diagnostics above and ensure the committed lockfile is current."))),
            Err(why) => Err(failed(why)),
        }
    }

    /// Copies those of `files` that `from` holds into the `bin/` of `tree`, and records the size of each program there.
    pub fn put<'a>(&self, from: &str, tree: &str, files: impl Iterator<Item = &'a str>) -> Result<(), String> {
        let bin = join(&[tree, BIN]);
        fs::create_dir_all(&bin).map_err(|why| format!("{bin} cannot be made: {why}"))?;
        for file in files {
            let source = join(&[from, file]);
            if exists(&source) {
                place(&bin, file, |fresh| copy_program(&source, fresh, |a, b| fs::copy(a, b)))
                    .map_err(|why| format!("{source} cannot be copied into {bin}: {why}"))?;
            }
        }
        let sizes: BTreeMap<&str, u64> = self.files.iter().filter_map(|file| Some((file.as_str(), size_of(tree, file)?))).collect();
        let mut hashes = BTreeMap::new();
        for file in sizes.keys() {
            hashes.insert(file, digest(tree, file).map_err(|why| format!("cannot verify {file}: {why}"))?);
        }
        place(tree, DIGESTS, |fresh| fs::write(fresh, format!("{}\n", json!(hashes)))).map_err(|why| format!("cannot record program digests: {why}"))?;
        place(tree, SIZES, |fresh| fs::write(fresh, format!("{}\n", json!(sizes)))).map_err(|why| format!("the sizes of the programs in {bin} cannot be recorded: {why}"))
    }
}

fn manifest<T: serde::de::DeserializeOwned>(tree: &str, name: &str) -> Option<BTreeMap<String, T>> {
    match fs::read(join(&[tree, name])) {
        Err(why) if why.kind() == io::ErrorKind::NotFound => None,
        Ok(bytes) => Some(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(_) => Some(BTreeMap::new()),
    }
}

fn copy_program(source: &str, fresh: &str, copy: impl FnOnce(&str, &str) -> io::Result<u64>) -> io::Result<()> {
    let expected = digest_path(source)?;
    copy(source, fresh)?;
    if digest_path(fresh)? != expected {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the program copy differs from its source"));
    }
    Ok(())
}

fn digest(tree: &str, file: &str) -> io::Result<String> {
    digest_path(&join(&[tree, BIN, file]))
}

fn digest_path(path: &str) -> io::Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn size_of(tree: &str, file: &str) -> Option<u64> {
    fs::metadata(join(&[tree, BIN, file])).ok().map(|found| found.len())
}

/// Puts what `make` writes at `folder/file`: under another name until it is whole and on the disk itself, so neither a run
/// that is cut off nor a power cut leaves a part of it under its own.
fn place(folder: &str, file: &str, make: impl Fn(&str) -> io::Result<()>) -> io::Result<()> {
    let fresh = join(&[folder, &format!(".{file}.new")]);
    make(&fresh)?;
    fs::OpenOptions::new().write(true).open(&fresh)?.sync_all()?;
    persist(|| fs::rename(&fresh, join(&[folder, file])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_copy_never_replaces_a_program() {
        let root = std::env::temp_dir().join(format!("kit-copy-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let source = root.join("source");
        fs::write(&source, b"abc").unwrap();
        fs::write(root.join("probe"), b"old").unwrap();
        let result = place(root.to_str().unwrap(), "probe", |fresh| {
            copy_program(source.to_str().unwrap(), fresh, |_, dest| fs::write(dest, b"bad").map(|_| 3))
        });
        let kept = fs::read(root.join("probe")).unwrap();
        fs::remove_dir_all(root).unwrap();
        assert!(result.is_err() && kept == b"old");
    }

    #[test]
    fn same_size_damage_requires_a_new_program() {
        let root = std::env::temp_dir().join(format!("kit-damage-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let dir = root.to_str().unwrap();
        let programs = Programs { files: vec!["probe".into()], packages: vec![] };
        fs::write(root.join("probe"), b"abc").unwrap();
        programs.put(dir, dir, ["probe"].into_iter()).unwrap();
        assert!(programs.missing(dir).is_empty());
        fs::write(root.join("bin/probe"), b"bad").unwrap();
        let missing = programs.missing(dir);
        fs::remove_file(root.join(DIGESTS)).unwrap();
        assert!(programs.missing(dir).is_empty(), "legacy size manifest");
        fs::write(root.join(SIZES), "{").unwrap();
        assert_eq!(programs.missing(dir), vec!["probe"]);
        fs::remove_dir_all(root).unwrap();
        assert_eq!(missing, vec!["probe"]);
    }

    #[test]
    fn stale_lockfile_stops_native_publication() {
        let tree = std::env::temp_dir().join(format!("kit-publish-locked-{}", std::process::id()));
        fs::create_dir_all(tree.join("rust/src")).unwrap();
        fs::write(tree.join("rust/Cargo.toml"), "[package]\nname='testkit'\nversion='0.2.0'\nedition='2021'\n[workspace]\n").unwrap();
        fs::write(tree.join("rust/src/main.rs"), "fn main() {}").unwrap();
        let lock = tree.join("rust/Cargo.lock");
        let old = "version = 3\n[[package]]\nname='testkit'\nversion='0.1.0'\n";
        fs::write(&lock, old).unwrap();
        let programs = Programs { files: vec![format!("testkit{EXE}")], packages: vec!["testkit".into()] };
        let mut env = Env::from_process();
        env.set("CARGO_NET_OFFLINE", "true");
        let dir = tree.to_str().unwrap();
        let result = programs.build(dir, tree.join("target").to_str().unwrap(), dir, &env);
        let unchanged = fs::read_to_string(lock).unwrap() == old;
        fs::remove_dir_all(tree).unwrap();
        assert!(unchanged && result.is_err_and(|message| message.contains("--locked")));
    }
}
