//! Whether a source file is part of its crate's own tests alone, so that a build which has the crate as a dependency never
//! reads it: cargo compiles a dependency's library without `cfg(test)`.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use kit_base::file_memo::FileMemo;
use kit_base::jspath::{self, Style};
use kit_base::Env;
use regex::Regex;

use super::cargo_targets::package_dir;
use crate::rust_modules::{is_rust, norm, parse, walk, without_tests, Declared};

/// Enough for the sources of the largest crates.
const MOST_KEPT_FILES: usize = 8192;
/// What a library is compiled from; the program beside it is read too, though no dependency has it built.
const ROOTS: [&str; 2] = ["src/lib.rs", "src/main.rs"];

fn text(file: &str) -> Option<String> {
    std::fs::read(file).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn walkable(declared: Arc<Declared>) -> Option<Arc<Declared>> {
    (!declared.unwalkable).then_some(declared)
}

/// The declarations of `file`, with those of its tests.
fn all(file: &str) -> Option<Arc<Declared>> {
    static ALL: FileMemo<Declared> = FileMemo::holding(MOST_KEPT_FILES);
    walkable(ALL.try_get(file, || text(file).map(|source| parse(&source)).ok_or(())).ok()?)
}

fn untested(file: &str) -> Option<Arc<Declared>> {
    static UNTESTED: FileMemo<Declared> = FileMemo::holding(MOST_KEPT_FILES);
    walkable(UNTESTED.try_get(file, || text(file).map(|source| parse(&without_tests(&source))).ok_or(())).ok()?)
}

fn proved(path: &str) -> Option<bool> {
    let package = package_dir(path)?;
    let at = |below: &str| jspath::join(Style::native(), &[&package, below]);
    // A build script may read any file, and a manifest with a path of its own may name other roots.
    let own_layout = Regex::new(r"(?m)^\s*(?:path|build)\s*=").ok()?;
    if Path::new(&at("build.rs")).exists() || own_layout.is_match(&text(&at("Cargo.toml"))?) || !Path::new(&at(ROOTS[0])).exists() {
        return None;
    }
    let roots: Vec<String> = ROOTS.iter().map(|root| at(root)).filter(|root| Path::new(root).exists()).collect();
    let target = norm(path);
    let present = |file: &str| Path::new(file).exists();
    let compiled = walk(&roots, path, present, untested)?;
    if compiled.contains(&target) || !walk(&roots, path, present, all)?.contains(&target) {
        return Some(false);
    }
    // As `include_str!` does: a source that names the file may read it.
    let name = jspath::basename(Style::native(), path).to_lowercase();
    let names_it = |file: &String| text(file).is_none_or(|source| without_tests(&source).to_lowercase().contains(&name));
    Some(!compiled.iter().any(names_it))
}

static WALKS: AtomicUsize = AtomicUsize::new(0);

/// How often this process has followed a crate's `mod` lines for an answer: what a timing only hints at.
pub fn walks() -> usize {
    WALKS.load(Ordering::Relaxed)
}

/// True only when it is certain: each `mod` line that leads to `path` stands under `#[cfg(test)]` itself or in a file that
/// only such a line leads to. Any doubt is false. It looks for every file the crate's `mod` lines may name, so one
/// judgement, which asks for each build and each look, has one answer: that of `path` at `now_ms`.
pub fn is_only_in_tests(path: &str, now_ms: i64, env: &Env) -> bool {
    is_rust(path)
        && env.once("only_in_tests", &format!("{now_ms} {path}"), |_| {
            WALKS.fetch_add(1, Ordering::Relaxed);
            proved(path).unwrap_or(false)
        })
}
