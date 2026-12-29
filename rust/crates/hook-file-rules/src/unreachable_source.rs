//! A Rust source file no build can read (hooks/lib/unreachable-source.mjs). Cargo reads a file only through a target
//! location (`src/main.rs`, `src/lib.rs`, `build.rs`, `src/bin`, `tests`, `examples`, `benches`) or through a chain of
//! `mod name;` declarations from one (`kit_broker::rust_modules`).
//!
//! A crate that uses a custom target `path =` in its manifest, or a file that cannot be walked, is not walked: there a
//! file is unreachable only when no file of the crate names its module at all.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use kit_base::file_memo::{stamp_from, FileMemo, Stamp};
use kit_base::jspath::{basename, dirname, join, Style};
use kit_broker::rust_modules::{is_rust, module_name, norm, parse, walk, Declared};

use crate::pattern::{lazy, pattern, slashed};

const MANIFEST: &str = "Cargo.toml";
/// Enough for the sources of the largest crates.
const MOST_KEPT_FILES: usize = 8192;
const SKIPPED_DIRS: &[&str] = &["target", ".git", "node_modules"];
const ROOT_TARGETS: &[&str] = &["main.rs", "lib.rs", "build.rs"];
const DISCOVERED_DIRS: &[&[&str]] = &[&["src", "bin"], &["tests"], &["examples"], &["benches"]];

fn crate_root(file: &str) -> Option<String> {
    let style = Style::native();
    let mut dir = dirname(style, file);
    loop {
        if Path::new(&join(style, &[&dir, MANIFEST])).exists() {
            return Some(dir);
        }
        let parent = dirname(style, &dir);
        if parent == dir {
            return None;
        }
        dir = parent;
    }
}

fn read(path: &str) -> Option<String> {
    fs::read(path).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// A source file as its folder lists it: the stamp costs no call on the file.
struct Listed {
    path: String,
    stamp: Option<Stamp>,
}

/// What asking has cost this process: how often it was asked, and how often a source was read for the answer. A test
/// holds them, since they say what a timing only hints at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tally {
    pub asks: usize,
    pub reads: usize,
}

static ASKS: AtomicUsize = AtomicUsize::new(0);
static READS: AtomicUsize = AtomicUsize::new(0);

pub fn tally() -> Tally {
    Tally { asks: ASKS.load(Ordering::Relaxed), reads: READS.load(Ordering::Relaxed) }
}

fn read_source(path: &str) -> Option<String> {
    READS.fetch_add(1, Ordering::Relaxed);
    read(path)
}

/// The text of a listed source, kept while the file stays the same: one edit asks twice about the same crate.
fn source(file: &Listed) -> Option<Arc<String>> {
    static SOURCES: FileMemo<String> = FileMemo::holding(MOST_KEPT_FILES);
    SOURCES.try_get_at(&file.path, file.stamp, || read_source(&file.path).ok_or(())).ok()
}

fn rust_files(dir: &str, out: &mut Vec<Listed>) -> Option<()> {
    let mut entries: Vec<_> = fs::read_dir(dir).ok()?.collect::<Result<_, _>>().ok()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let kind = entry.file_type().ok()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = join(Style::native(), &[dir, &name]);
        if kind.is_dir() && !SKIPPED_DIRS.contains(&name.as_str()) {
            rust_files(&path, out)?;
        } else if kind.is_file() && is_rust(&name) {
            out.push(Listed { path, stamp: entry.metadata().ok().and_then(|meta| stamp_from(&meta)) });
        }
    }
    Some(())
}

fn discovered(root: &str, file: &str) -> bool {
    let below = slashed(file.get(root.len()..).unwrap_or(""));
    let segments: Vec<&str> = below.split('/').filter(|s| !s.is_empty()).collect();
    let root_target = |name: &str| ROOT_TARGETS.contains(&name);
    matches!(segments.as_slice(), [name] if root_target(name))
        || matches!(segments.as_slice(), ["src", name] if root_target(name))
        || DISCOVERED_DIRS.iter().any(|prefix| segments.starts_with(prefix))
}

/// Kept while the file stays the same: working it out for a whole crate at every held edit costs many times the hook's
/// budget.
fn declared(file: &str, stamp: Option<Stamp>) -> Option<Arc<Declared>> {
    static DECLARED: FileMemo<Declared> = FileMemo::holding(MOST_KEPT_FILES);
    DECLARED.try_get_at(file, stamp, || read_source(file).map(|source| parse(&source)).ok_or(())).ok()
}

fn walked_from(entries: &[&Listed], files: &[Listed], target: &str) -> Option<HashSet<String>> {
    let present: HashMap<String, Option<Stamp>> = files.iter().map(|f| (norm(&f.path), f.stamp)).collect();
    let entries: Vec<String> = entries.iter().map(|f| f.path.clone()).collect();
    let stamp_of = |file: &str| present.get(&norm(file)).copied().flatten();
    walk(&entries, target, |key| present.contains_key(key), |file| declared(file, stamp_of(file)))
}

fn unreachable(file: &str) -> Option<bool> {
    let root = crate_root(file)?;
    if discovered(&root, file) {
        return Some(false);
    }
    let mut files = Vec::new();
    rust_files(&root, &mut files)?;
    let target = norm(file);
    let named = pattern(&format!(
        r"(?-u:\b)mod{{S}}+{}(?-u:\b)|{}",
        regex::escape(&module_name(file)),
        regex::escape(basename(Style::native(), file))
    ));
    // A file no other file names is on no chain, whatever the layout; most files are named early in the listing.
    if !files.iter().any(|f| norm(&f.path) != target && source(f).is_some_and(|text| named.is_match(&text))) {
        return Some(true);
    }
    let manifest = read(&join(Style::native(), &[&root, MANIFEST]))?;
    if lazy!(r"(?m)^{S}*path{S}*=").is_match(&manifest) || files.iter().any(|f| declared(&f.path, f.stamp).is_some_and(|d| d.unwalkable)) {
        return Some(false);
    }
    let entries: Vec<&Listed> = files.iter().filter(|f| discovered(&root, &f.path)).collect();
    Some(!walked_from(&entries, &files, file)?.contains(&target))
}

/// True only when the answer is certain; any doubt is false (the write stays held). `file` is absolute.
pub fn is_unreachable_source(file: &str) -> bool {
    ASKS.fetch_add(1, Ordering::Relaxed);
    is_rust(file) && unreachable(file).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;
    use kit_base::jspath::resolve;

    #[test]
    fn only_a_file_no_declaration_chain_reaches_is_unreachable() {
        let temp = TempDir::new("unreachable");
        temp.write("Cargo.toml", "[package]\nname = \"a\"\n");
        temp.write("src/lib.rs", "// mod ghost;\nmod used;\nconst S: &str = \"mod quoted;\";\n");
        temp.write("src/used.rs", "mod deeper;\n");
        let path = |below: &str| resolve(Style::native(), &temp.path(below), &[]);
        assert!(!is_unreachable_source(&path("src/lib.rs")));
        assert!(!is_unreachable_source(&path("src/used.rs")));
        assert!(!is_unreachable_source(&path("src/used/deeper.rs")));
        assert!(!is_unreachable_source(&path("tests/new.rs")));
        assert!(!is_unreachable_source(&path("notes.md")));
        for dead in ["src/orphan.rs", "src/ghost.rs", "src/quoted.rs"] {
            assert!(is_unreachable_source(&path(dead)), "{dead}");
        }
    }

    #[test]
    fn a_file_a_path_attribute_places_is_reachable_and_the_answer_follows_the_source() {
        let temp = TempDir::new("unreachable-path");
        temp.write("Cargo.toml", "[package]\nname = \"a\"\n");
        temp.write("src/lib.rs", "#[path = \"deep.rs\"]\nmod renamed;\n");
        let path = |below: &str| resolve(Style::native(), &temp.path(below), &[]);
        assert!(!is_unreachable_source(&path("src/deep.rs")));
        temp.write("src/lib.rs", "fn nothing_declared() {}\n");
        assert!(is_unreachable_source(&path("src/deep.rs")));
    }

    #[test]
    fn a_path_attribute_in_an_unlinked_file_links_nothing() {
        let temp = TempDir::new("unreachable-path-unlinked");
        temp.write("Cargo.toml", "[package]\nname = \"a\"\n");
        temp.write("src/lib.rs", "mod boss;\n");
        temp.write("src/boss/mod.rs", "mod phases;\n");
        temp.write("src/boss/phases.rs", "#[cfg(test)]\n#[path = \"phase_tests.rs\"]\nmod tests;\n");
        temp.write("src/boss/guard.rs", "#[cfg(test)]\n#[path = \"guard_tests.rs\"]\nmod tests;\n");
        temp.write("src/boss/guard_tests.rs", "mod helpers;\n");
        let path = |below: &str| resolve(Style::native(), &temp.path(below), &[]);
        assert!(is_unreachable_source(&path("src/boss/guard_tests.rs")), "no mod line reaches guard.rs");
        assert!(!is_unreachable_source(&path("src/boss/phase_tests.rs")));
        temp.write("src/boss/mod.rs", "mod phases;\nmod guard;\n");
        assert!(!is_unreachable_source(&path("src/boss/guard_tests.rs")));
        // A file a path attribute loads names its own modules beside itself.
        assert!(!is_unreachable_source(&path("src/boss/helpers.rs")));
    }

    #[test]
    fn a_layout_that_cannot_be_walked_holds_any_named_module() {
        let temp = TempDir::new("unreachable-loose");
        temp.write("Cargo.toml", "[package]\nname = \"a\"\n");
        temp.write("src/lib.rs", "mod inner { mod placed; }\n");
        let path = |below: &str| resolve(Style::native(), &temp.path(below), &[]);
        assert!(!is_unreachable_source(&path("src/inner/placed.rs")));
        assert!(is_unreachable_source(&path("src/orphan.rs")));
    }
}
