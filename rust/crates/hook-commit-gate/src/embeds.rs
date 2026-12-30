//! The files a crate's Rust source embeds. What each source embeds is kept on disk per file version, so a commit reads
//! only the sources that changed.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::private_dir::private_dir;
use kit_base::runner::{run_program, Ending, Program};
use kit_base::stat_cache::{mtime_ms, path_key, stat_cached_within, FileStat};
use kit_base::Env;
use regex::Regex;
use serde_json::{json, Value};

use crate::docs::crate_of;
use crate::repo::Repo;

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static EMBED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r#"(\bdoc\s*=\s*)?\binclude(?:_str|_bytes)?!\s*[(\[{]\s*(?:"([^"\\]+)"|concat!\s*\(\s*env!\s*\(\s*"#,
        r#""CARGO_MANIFEST_DIR"\s*\)\s*,\s*"([^"\\]+)"\s*,?\s*\))\s*,?\s*[)\]}]"#
    ))
});
static FENCE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*```\s*([\w,-]*)"));
static RUST_FENCE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^$|^(rust|no_run|should_panic|compile_fail|edition\d+)\b"));
static PACKAGE_NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r#"(?m)^\s*\[package\][^\[]*?^\s*name\s*=\s*"([^"]+)""#));

/// With more sources to read, a commit asks git which of them name its files, and leaves the reading to [`fill`].
const READ_BY_A_COMMIT: usize = 100;
/// More names than this may not fit a command line.
const NAMES_ASKED: usize = 200;
/// git grep's exit status when no file holds the text.
const NONE_FOUND: i32 = 1;

pub struct Embed {
    pub file: String,
    pub krate: String,
    pub name: String,
    pub embedder: String,
    pub doc: bool,
}

fn has_doctest(text: &str) -> bool {
    let mut open = false;
    for fence in text.lines().filter_map(|line| FENCE.captures(line)) {
        if !open && RUST_FENCE.is_match(&fence[1]) {
            return true;
        }
        open = !open;
    }
    false
}

/// Every Rust source of the work tree that git does not ignore. A folder's listing carries its files' times.
fn sources(repo: &Repo) -> Vec<FileStat> {
    let listed = repo.git(&["ls-files", "--cached", "--others", "--exclude-standard", "--", "*.rs"]);
    let mut folders: BTreeMap<&str, HashSet<&str>> = BTreeMap::new();
    for path in listed.lines() {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        folders.entry(folder).or_default().insert(name);
    }
    let mut found = Vec::new();
    for (folder, names) in folders {
        let entries = fs::read_dir(repo.path(folder)).and_then(|entries| entries.collect::<Result<Vec<_>, _>>());
        for entry in repo.read_or_note(folder, entries).unwrap_or_default() {
            let Ok(name) = entry.file_name().into_string() else { continue };
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_file() && names.contains(name.as_str()) {
                let path = jspath::join(Style::Posix, &[folder, &name]);
                found.push(FileStat { path, name, mtime_ms: mtime_ms(&meta), size: meta.len() });
            }
        }
    }
    found
}

/// The embeds `source` names, each as `[in a doc attribute, path from its folder, path from its crate]`; null when it
/// cannot be read.
fn named_by(repo: &Repo, source: &str) -> Value {
    let bytes = repo.read_or_note(source, fs::read(repo.path(source)));
    bytes.map_or(Value::Null, |bytes| named_in(&String::from_utf8_lossy(&bytes)))
}

fn named_in(text: &str) -> Value {
    if !text.contains("include") {
        return json!([]);
    }
    let code: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    let part = |hit: Option<regex::Match>| hit.map(|m| m.as_str().to_string());
    EMBED.captures_iter(&code).map(|hit| json!([hit.get(1).is_some(), part(hit.get(2)), part(hit.get(3))])).collect()
}

/// Where the embeds are kept: outside the kit's own folder, which each publish replaces, and where no other user can plant
/// any. `None` when this machine has no such folder.
fn kept_in(env: &Env) -> Option<String> {
    let named = env.non_empty("CLAUDE_KIT_CACHE_DIR").map(str::to_string);
    named.or_else(|| Some(private_dir("claude-kit-embeds", env)).filter(|dir| !dir.is_empty()))
}

/// What each source embeds, `None` with nothing read when more than `most` sources are not kept as they are now.
fn embeds_of(repo: &Repo, sources: &[FileStat], most: usize) -> Option<Vec<Value>> {
    let Some(kept) = kept_in(repo.env) else {
        return (sources.len() <= most).then(|| sources.iter().map(|source| named_by(repo, &source.path)).collect());
    };
    let cache = format!("embeds-{}", path_key(repo.root));
    stat_cached_within(most, &kept, &cache, sources, |source| named_by(repo, source))
}

/// Reads and keeps what every source of the repo embeds.
pub fn fill(repo: &Repo) {
    let sources = sources(repo);
    // No source at all may be a git that did not answer: what is kept stays.
    if !sources.is_empty() {
        embeds_of(repo, &sources, usize::MAX);
    }
}

/// The sources that hold the name of one of `files`, every one for more names than git can be asked. An embed ends in
/// the file's name as it is: its path holds no escape.
fn naming(repo: &Repo, files: &[String], mut sources: Vec<FileStat>) -> Vec<FileStat> {
    let names: BTreeSet<&str> = files.iter().map(|file| jspath::basename(Style::Posix, file)).collect();
    if names.len() > NAMES_ASKED {
        return sources;
    }
    let mut args = vec!["grep", "-l", "-F", "--untracked", "--no-recurse-submodules", "--no-color"];
    args.extend(names.iter().flat_map(|name| ["-e", name]));
    args.extend(["--", "*.rs"]);
    let mut env = repo.env.clone();
    env.set("LC_ALL", "C");
    let ran = run_program(&Program { program: "git", args: &args, cwd: repo.root, env: &env, stdin: None, limit_ms: Some(repo.left_ms()) });
    let said = String::from_utf8_lossy(&ran.stderr);
    // git names a file it cannot open and ends as if that file held nothing.
    let is_whole = !said.lines().any(|line| line.starts_with("error:"));
    if !is_whole || !matches!(ran.ending, Ending::Exited(Some(0 | NONE_FOUND))) {
        repo.note_unread(format!("git grep gave no whole answer ({:?}): {said}", ran.ending));
        return Vec::new();
    }
    // The search passes over a tracked source that an ignore rule names, so each of those is read.
    let ignored = repo.git(&["ls-files", "--cached", "--ignored", "--exclude-standard", "--", "*.rs"]);
    let out = String::from_utf8_lossy(&ran.stdout);
    let found: HashSet<&str> = out.lines().chain(ignored.lines()).collect();
    sources.retain(|source| found.contains(source.path.as_str()));
    sources
}

/// The embeds of `files` in the repo's Rust sources, but for a crate's own `.rs` files.
pub fn embedded(repo: &Repo, files: &[String]) -> Vec<Embed> {
    if files.is_empty() {
        return Vec::new();
    }
    let mut sources = sources(repo);
    let named = embeds_of(repo, &sources, READ_BY_A_COMMIT).unwrap_or_else(|| {
        sources = naming(repo, files, std::mem::take(&mut sources));
        sources.iter().map(|source| named_by(repo, &source.path)).collect()
    });
    let mut found: Vec<Embed> = Vec::new();
    for (source, named) in sources.iter().zip(&named) {
        let hits = named.as_array().map_or(&[][..], Vec::as_slice);
        if hits.is_empty() {
            continue;
        }
        let embedder = &source.path;
        let Some(krate) = crate_of(repo, embedder) else { continue };
        let folder = embedder.rsplit_once('/').map_or("", |(dir, _)| dir);
        for hit in hits {
            let doc = hit[0] == true;
            let file = match (hit[1].as_str(), hit[2].as_str()) {
                (Some(relative), _) => jspath::join(Style::Posix, &[folder, relative]),
                (None, Some(manifest)) => jspath::join(Style::Posix, &[&krate, &format!(".{manifest}")]),
                (None, None) => continue,
            };
            let own_source = || file.ends_with(".rs") && crate_of(repo, &file).as_ref() == Some(&krate);
            if !files.contains(&file) || own_source() || (doc && !has_doctest(&repo.read(&file))) {
                continue;
            }
            if found.iter().any(|e| e.file == file && e.embedder == *embedder) {
                continue;
            }
            let manifest = repo.read(&jspath::join(Style::Posix, &[&krate, "Cargo.toml"]));
            let folder_name = || jspath::basename(Style::native(), &jspath::join(Style::native(), &[repo.root, &krate])).to_string();
            let name = PACKAGE_NAME.captures(&manifest).map_or_else(folder_name, |c| c[1].to_string());
            found.push(Embed { file, krate: krate.clone(), name, embedder: embedder.clone(), doc });
        }
    }
    found
}
