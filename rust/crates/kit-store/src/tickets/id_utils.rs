//! Ids of the `.ai` markdown stores (scripts/id-utils.mjs): `<KEY>-<TYPE><NUM>`, scanned from the files. `ai_dir` is
//! the resolved store directory.

use std::cmp::Ordering;
use std::fs::{DirEntry, Metadata};
use std::io;
use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_base::stat_cache::{mtime_ms, path_key, stat_cached, FileStat};
use regex::Regex;
use serde_json::Value;

use super::frontmatter::{field, frontmatter_block};
use super::js_text::locale_compare;

pub use super::id_checks::{
    check_ids, find_collisions, find_mismatches, find_regression_gaps, regression_remedy, Collision, Gap, IdCheck, Mismatch,
};

/// Store folder to the type letter of its ids.
pub const STORE_TYPE: &[(&str, &str)] =
    &[("tickets", "T"), ("decisions", "D"), ("notes", "N"), ("questions", "Q"), ("requests", "R"), ("epics", "E")];

const SKIP: &[&str] = &["_TEMPLATE.md", "README.md", "INDEX.md", "REGRESSIONS.md", "ROADMAP.md"];
const KNOWN_STORE_ORDER: &[&str] = &["tickets", "decisions", "notes", "questions", "inbox", "requests", "epics"];
const NON_STORE_DIRS: &[&str] = &["archive", "resolved", "reminders", "red-by-design"];
const DEFAULT_PAD: usize = 3;

pub fn store_letter(store: &str) -> &str {
    STORE_TYPE.iter().find(|(name, _)| *name == store).map_or(store, |(_, letter)| letter)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdConfig {
    pub key: String,
    pub pad: usize,
}

static KEY: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#"(?m)^[ \t]*key:[ \t]*["']?([A-Za-z][A-Za-z0-9]*)["']?"#).ok());
static PAD: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?m)^[ \t]*pad:[ \t]*([0-9]+)").ok());
static FILE_ID: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^([A-Za-z][A-Za-z0-9]*?-[A-Za-z]?[0-9]+|[A-Za-z]+[0-9]+)").ok());
static STAMPED_FILE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^([A-Za-z][A-Za-z0-9]*-[0-9]{8}-[0-9]{6})\.md$").ok());
static TRAILING: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^([^\n\r]*?)([0-9]+)$").ok());
static CLAIM: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^(?:[^\n\r]*-)?([A-Za-z])?([0-9]+)$").ok());

pub(super) fn read_text(file: &Path) -> io::Result<String> {
    Ok(String::from_utf8_lossy(&local_files::read(&file.to_string_lossy())?).into_owned())
}

/// The key and display width of `<ai_dir>/config.yml`; defaults when unreadable.
pub fn read_id_config(ai_dir: &Path) -> IdConfig {
    let text = read_text(&ai_dir.join("config.yml")).unwrap_or_default();
    let first = |pattern: &Option<Regex>| pattern.as_ref().and_then(|p| p.captures(&text)).map(|c| c[1].to_string());
    IdConfig {
        key: first(&KEY).unwrap_or_default(),
        pad: first(&PAD).and_then(|pad| pad.parse().ok()).unwrap_or(DEFAULT_PAD),
    }
}

/// The names in a folder in the order `readdirSync` returns them, each with whether it is a folder.
pub(super) fn names(dir: &Path) -> io::Result<Vec<(String, bool)>> {
    let mut out: Vec<(String, bool)> = local_files::entries(&dir.to_string_lossy())?
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.file_type().is_ok_and(|t| t.is_dir())))
        .collect();
    out.sort();
    Ok(out)
}

fn store_dirs(ai_dir: &Path) -> Vec<String> {
    let mut have: Vec<String> = names(ai_dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|(name, is_dir)| *is_dir && !name.starts_with('.') && !NON_STORE_DIRS.contains(&name.as_str()))
        .map(|(name, _)| name)
        .collect();
    have.sort_by_key(|name| KNOWN_STORE_ORDER.iter().position(|known| known == name).unwrap_or(KNOWN_STORE_ORDER.len()));
    have
}

pub(super) fn item_file(name: &str) -> bool {
    name.len() > ".md".len() && name.ends_with(".md") && !SKIP.contains(&name)
}

/// The folders of the `.ai` folder that hold the items of `store`.
pub fn subdirs(store: &str) -> Vec<String> {
    let mut out = vec![store.to_string()];
    if store == "tickets" {
        out.push(format!("{store}/archive"));
    }
    out
}

/// `storeEntry`: true when this `.ai`-relative path, with `/`, names an item file.
pub fn is_item_path(relpath: &str) -> bool {
    let mut parts = relpath.split('/').collect::<Vec<_>>();
    let file = parts.pop().unwrap_or("");
    let Some((store, deeper)) = parts.split_first() else { return false };
    !store.starts_with('.') && !NON_STORE_DIRS.contains(store) && item_file(file) && (deeper.is_empty() || (*store == "tickets" && deeper == ["archive"]))
}

/// The id token a file name starts with, "" when none; a time-stamped capture's whole stem.
pub fn id_from_filename(name: &str) -> &str {
    if let Some(stamped) = STAMPED_FILE.as_ref().and_then(|p| p.captures(name)).and_then(|c| c.get(1)) {
        return stamped.as_str();
    }
    FILE_ID.as_ref().and_then(|p| p.find(name)).map_or("", |m| m.as_str())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub store: String,
    /// Forward slashes on every system.
    pub sub: String,
    pub file: String,
    pub fm_id: String,
    pub file_id: String,
}

impl Item {
    pub fn rel_path(&self) -> String {
        format!("{}/{}", self.sub, self.file)
    }
}

/// Every item of every store; the id prefers the frontmatter's over the file name's.
pub fn scan_stores(ai_dir: &Path) -> io::Result<Vec<Item>> {
    let mut items = Vec::new();
    for store in store_dirs(ai_dir) {
        for sub in subdirs(&store) {
            let dir = ai_dir.join(&sub);
            if !local_files::exists(&dir.to_string_lossy()) {
                continue;
            }
            for (file, _) in names(&dir)? {
                if !item_file(&file) {
                    continue;
                }
                let fm_id = field(frontmatter_block(&read_text(&dir.join(&file))?), "id");
                let file_id = id_from_filename(&file).to_string();
                let id = if fm_id.is_empty() { file_id.clone() } else { fm_id.clone() };
                items.push(Item { id, store: store.clone(), sub: sub.clone(), file, fm_id, file_id });
            }
        }
    }
    Ok(items)
}

/// [`scan_stores`], opening only the files whose time or size changed since the last scan kept in `cache`.
pub fn scan_stores_cached(ai_dir: &str, cache: &str) -> Vec<Item> {
    scan_kept(ai_dir, cache).0
}

/// [`scan_stores_cached`], with how many of its files could be read.
fn scan_kept(ai_dir: &str, cache: &str) -> (Vec<Item>, usize) {
    let files = stat_store_files(Path::new(ai_dir));
    let path = |file: &StoreFile| jspath::join(Style::native(), &[ai_dir, &file.sub, &file.file]);
    let stats: Vec<FileStat> =
        files.iter().map(|file| FileStat { path: path(file), name: file.file.clone(), mtime_ms: file.mtime_ms, size: file.size }).collect();
    let id = |path: &str| read_text(Path::new(path)).map_or(Value::Null, |text| Value::from(field(frontmatter_block(&text), "id")));
    let ids = stat_cached(cache, &format!("store-ids-{}", path_key(ai_dir)), &stats, id);
    let read = ids.iter().filter(|id| !id.is_null()).count();
    let item =|(file, id): (StoreFile, Value)| {
        let (fm_id, file_id) = (id.as_str().unwrap_or_default().to_string(), id_from_filename(&file.file).to_string());
        let id = if fm_id.is_empty() { file_id.clone() } else { fm_id.clone() };
        Item { id, store: file.store, sub: file.sub, file: file.file, fm_id, file_id }
    };
    (files.into_iter().zip(ids).map(item).collect(), read)
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoreFile {
    pub store: String,
    pub sub: String,
    pub file: String,
    pub rel_path: String,
    pub mtime_ms: f64,
    pub size: u64,
}

/// The item files of a folder by name, each with what the listing of the folder says of it: on Windows that asks the disk
/// nothing more. A link is asked for the file it leads to.
fn listed(dir: &Path) -> Vec<(String, Metadata)> {
    let meta = |entry: &DirEntry| {
        let own = entry.metadata()?;
        if own.file_type().is_symlink() { local_files::metadata(&entry.path().to_string_lossy()) } else { Ok(own) }
    };
    let mut out: Vec<(String, Metadata)> = local_files::entries(&dir.to_string_lossy())
        .into_iter()
        .flatten()
        .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry))
        .filter(|(name, _)| item_file(name))
        .filter_map(|(name, entry)| Some((name, meta(&entry).ok()?)))
        .collect();
    out.sort_by(|(a, _), (b, _)| a.cmp(b));
    out
}

/// Every indexed markdown file with its time and size, no body read.
pub fn stat_store_files(ai_dir: &Path) -> Vec<StoreFile> {
    let mut out = Vec::new();
    for store in store_dirs(ai_dir) {
        for sub in subdirs(&store) {
            for (file, meta) in listed(&ai_dir.join(&sub)) {
                let rel_path = format!("{sub}/{file}");
                out.push(StoreFile { store: store.clone(), sub: sub.clone(), file, rel_path, mtime_ms: mtime_ms(&meta), size: meta.len() });
            }
        }
    }
    out
}

fn split_number(id: &str) -> Option<(String, u64)> {
    let found = TRAILING.as_ref()?.captures(id)?;
    Some((found[1].to_string(), found[2].parse().unwrap_or(u64::MAX)))
}

/// Ids in order: the prefix by locale, then the trailing number by value.
pub fn compare_ids(a: &str, b: &str) -> Ordering {
    match (split_number(a), split_number(b)) {
        (Some((pa, na)), Some((pb, nb))) => locale_compare(&pa, &pb).then(na.cmp(&nb)),
        _ => locale_compare(a, b),
    }
}

/// The highest number any file claims for the store's type letter.
pub fn max_store_num(ai_dir: &Path, store: &str) -> io::Result<u64> {
    Ok(max_num(&scan_stores(ai_dir)?, store))
}

/// [`max_store_num`] of items already scanned.
pub fn max_num(items: &[Item], store: &str) -> u64 {
    let letter = store_letter(store);
    let mut max = 0;
    for item in items {
        for claim in [&item.id, &item.file_id] {
            let Some(found) = CLAIM.as_ref().and_then(|p| p.captures(claim)) else { continue };
            let counts = match found.get(1) {
                Some(typed) => typed.as_str().to_ascii_uppercase() == letter,
                None => item.store == store,
            };
            if counts {
                max = max.max(found[2].parse().unwrap_or(u64::MAX));
            }
        }
    }
    max
}

pub fn format_item_id(key: &str, store: &str, num: u64, pad: usize) -> String {
    format!("{key}-{}{num:0pad$}", store_letter(store))
}

/// The path of the first item file whose name starts with `id`. Opens none.
fn named(ai_dir: &Path, id: &str) -> Option<String> {
    let subs = store_dirs(ai_dir).into_iter().flat_map(|store| subdirs(&store));
    subs.into_iter().find_map(|sub| {
        let files = names(&ai_dir.join(&sub)).unwrap_or_default();
        files.iter().find(|(file, _)| item_file(file) && id_from_filename(file) == id).map(|(file, _)| format!("{sub}/{file}"))
    })
}

fn carrying(items: Vec<Item>, id: &str) -> Option<String> {
    items.into_iter().find(|item| item.id == id).map(|item| item.rel_path())
}

fn holder(ai_dir: &Path, id: &str) -> io::Result<Option<String>> {
    match named(ai_dir, id) {
        Some(path) => Ok(Some(path)),
        None => Ok(carrying(scan_stores(ai_dir)?, id)),
    }
}

/// How many item files the folders of the stores name. A folder that cannot be read is an error.
fn item_count(ai_dir: &Path) -> io::Result<usize> {
    let mut count = 0;
    for sub in store_dirs(ai_dir).into_iter().flat_map(|store| subdirs(&store)) {
        let dir = ai_dir.join(&sub);
        if local_files::exists(&dir.to_string_lossy()) {
            count += names(&dir)?.iter().filter(|(file, _)| item_file(file)).count();
        }
    }
    Ok(count)
}

/// The store-relative path of the file that holds `id`, for an id that should be free: no file is named by it, so every
/// item is looked at, by the scan kept in `cache`. An item that cannot be read is an error, as its id is not known.
pub fn holder_of_free(ai_dir: &str, id: &str, cache: &str) -> io::Result<Option<String>> {
    let dir = Path::new(ai_dir);
    if let Some(path) = named(dir, id) {
        return Ok(Some(path));
    }
    let count = item_count(dir)?;
    let (items, read) = scan_kept(ai_dir, cache);
    // The full scan says which file it is.
    Ok(carrying(if read == count { items } else { scan_stores(dir)? }, id))
}

pub fn id_exists(ai_dir: &Path, id: &str) -> io::Result<bool> {
    Ok(holder(ai_dir, id)?.is_some())
}

/// The store-relative path of the file holding `id`, "" when none. A file named by the id comes before one that only
/// carries it.
pub fn file_for_id(ai_dir: &Path, id: &str) -> io::Result<String> {
    Ok(holder(ai_dir, id)?.unwrap_or_default())
}
