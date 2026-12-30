//! What one cargo profile folder holds: what may be cleared, its size and its last use.
//!
//! A unit's paths are every `-<hash>` file of `deps` and `examples` and the `-<hash>` folder of `build`, its `.fingerprint` folder
//! last: cargo rebuilds a unit whose files are missing, and one whose files could not all go keeps the record that names it.
//!
//! What stays is everything directly in the folder (a program copied there by hand looks the same as cargo's) and every entry of
//! cargo's own folders whose name holds no hash a `.fingerprint` folder claims.
//!
//! A file with a link outside the item frees nothing, so it counts nothing. No link is followed inside the profile.
//! `.fingerprint` records count nothing either: they are a few KB each, and reading every file's size would double the disk's work.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use crate::generations::{parse_name, Hash};
use crate::last_use::{dependency_use, Unit};
use crate::stat::{entries, is_folder, join, stat, Stat};

const DEPS: &str = "deps";
const FINGERPRINT: &str = ".fingerprint";
const BUILD: &str = "build";
const INCREMENTAL: &str = "incremental";
const EXAMPLES: &str = "examples";
const OWN_FOLDERS: [&str; 5] = [DEPS, FINGERPRINT, BUILD, INCREMENTAL, EXAMPLES];
static CARGO_FILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\.cargo.*lock$|\.d$").expect("fixed pattern"));
static PROGRAM_UNIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(test|bench|example)-").expect("fixed pattern"));
static NOT_UNIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^dep-|\.json$|^invoked\.timestamp$|^output").expect("fixed pattern"));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// One crate's compile cache, `incremental/<crate>-<hash>`.
    Incremental,
    /// A test, bench or example program.
    Test,
    /// Any other compiled unit: a library, a build script and its output, a program.
    Unit,
    /// A whole build folder.
    Folder,
}

impl Kind {
    const ALL: [Kind; 4] = [Kind::Incremental, Kind::Test, Kind::Unit, Kind::Folder];

    pub fn text(self) -> &'static str {
        match self {
            Kind::Incremental => "incremental",
            Kind::Test => "test",
            Kind::Unit => "unit",
            Kind::Folder => "folder",
        }
    }

    pub fn named(text: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.text() == text)
    }
}

/// Why an item goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The drive is past a limit.
    Limit,
    /// Compile cache unused for over a day, on a drive that is filling.
    Stale,
    /// A whole folder unused past the idle limit.
    Idle,
}

impl Reason {
    pub fn text(self) -> &'static str {
        match self {
            Reason::Limit => "limit",
            Reason::Stale => "stale",
            Reason::Idle => "idle",
        }
    }
}

/// One thing that goes or stays as a whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub kind: Kind,
    pub name: String,
    pub paths: Vec<String>,
    /// What deleting it frees.
    pub bytes: u64,
    pub last_use: f64,
    /// Where it lies, as numbers of the survey; a whole folder has no profile.
    pub profile: Option<usize>,
    pub folder: usize,
    /// Compile cache of a folder in use: it goes between two builds.
    pub between: bool,
    pub reason: Option<Reason>,
}

impl Item {
    pub fn new(kind: Kind, name: &str, paths: Vec<String>, bytes: u64, last_use: f64) -> Item {
        Item { kind, name: name.to_string(), paths, bytes, last_use, profile: None, folder: 0, between: false, reason: None }
    }

    /// Its name within the profile.
    pub fn key(&self) -> (Kind, String) {
        (self.kind, self.name.clone())
    }
}

/// What a folder holds, and when anything directly in it last changed; `links` are its files with several names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Size {
    pub at: f64,
    pub own: u64,
    pub freed: u64,
    pub links: Vec<(String, u64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub name: String,
    pub bytes: u64,
    /// Proven cargo's own: a lock file, a dep-info file, or another name of a claimed unit's file.
    pub cargo: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Inventory {
    pub items: Vec<Item>,
    /// The bytes of the whole folder, a file with several names counted once.
    pub total: u64,
    pub kept: Vec<Kept>,
    /// The sizes to hand to the next reading, so an unchanged folder is not walked again.
    pub sizes: Vec<(String, Size)>,
}

/// The bytes of `files` and what removing them all frees.
fn weigh<'a>(files: impl Iterator<Item = &'a Stat>) -> Size {
    let mut size = Size::default();
    let mut seen: Vec<(u64, u64, u64, u64)> = Vec::new();
    let mut place: HashMap<u64, usize> = HashMap::new();
    for file in files {
        if file.links <= 1 {
            size.own += file.size;
            continue;
        }
        let at = *place.entry(file.id).or_insert_with(|| {
            seen.push((file.id, file.size, file.links, 0));
            seen.len() - 1
        });
        seen[at].3 += 1;
    }
    size.freed = size.own + seen.iter().filter(|(_, _, links, here)| here >= links).map(|(_, bytes, ..)| bytes).sum::<u64>();
    size.links = seen.into_iter().map(|(id, bytes, ..)| (id.to_string(), bytes)).collect();
    size
}

fn files_under(dir: &str, found: &mut Vec<Stat>) {
    for entry in entries(dir) {
        let path = join(dir, &entry.name);
        if entry.is_dir {
            files_under(&path, found);
        } else {
            found.extend(stat(&path).filter(|stat| !stat.is_link));
        }
    }
}

fn modified_ms(path: &str) -> f64 {
    stat(path).map_or(0.0, |stat| stat.modified_ms)
}

/// When a folder or a folder directly in it last changed: the last use of a compile cache.
pub fn newest_of(dir: &str) -> f64 {
    entries(dir).iter().filter(|entry| entry.is_dir).fold(modified_ms(dir), |newest, entry| newest.max(modified_ms(&join(dir, &entry.name))))
}

struct Record {
    hash: String,
    name: String,
    dir: String,
    file: Option<String>,
    built_ms: f64,
    last_use: f64,
}

struct Claimed {
    record: Record,
    files: Vec<(String, Stat)>,
    folders: Vec<(String, u64)>,
}

struct Left {
    name: String,
    bytes: u64,
    /// The file's number when it has other names.
    link: Option<u64>,
    cargo: bool,
}

/// One reading of a profile folder.
struct Reading<'a> {
    profile: &'a str,
    access_times: bool,
    before: &'a HashMap<String, Size>,
    sizes: Vec<(String, Size)>,
    total: u64,
    linked: HashMap<String, u64>,
    kept: Vec<Left>,
    units: Vec<Claimed>,
    by_hash: HashMap<String, usize>,
}

impl Reading<'_> {
    fn count(&mut self, size: &Size) {
        self.total += size.own;
        self.linked.extend(size.links.iter().cloned());
    }

    /// The size of a folder, walked only when it changed since it was last read.
    fn folder_size(&mut self, dir: &str, newest: f64) -> Size {
        let size = self.before.get(dir).filter(|known| known.at == newest).cloned().unwrap_or_else(|| {
            let mut files = Vec::new();
            files_under(dir, &mut files);
            Size { at: newest, ..weigh(files.iter()) }
        });
        self.sizes.push((dir.to_string(), size.clone()));
        self.count(&size);
        size
    }

    fn records(&self) -> Vec<Record> {
        let root = join(self.profile, FINGERPRINT);
        let mut records = Vec::new();
        for entry in entries(&root).iter().filter(|entry| entry.is_dir) {
            let Some(named) = parse_name(&entry.name, Hash::Artifact) else { continue };
            let dir = join(&root, &entry.name);
            let files: Vec<String> = entries(&dir).into_iter().map(|file| file.name).collect();
            let file = files.iter().find(|name| !NOT_UNIT.is_match(name)).cloned();
            let read = file.as_ref().map_or(files.as_slice(), std::slice::from_ref);
            let stats: Vec<Stat> = read.iter().filter_map(|name| stat(&join(&dir, name))).collect();
            let newest = |time: fn(&Stat) -> f64| stats.iter().map(time).fold(0.0, f64::max);
            let built_ms = if stats.is_empty() { modified_ms(&dir) } else { newest(|stat| stat.modified_ms) };
            let read_ms = if self.access_times { newest(|stat| stat.accessed_ms) } else { 0.0 };
            records.push(Record { hash: named.hash, name: named.of_crate, dir, file, built_ms, last_use: built_ms.max(read_ms) });
        }
        if !self.access_times {
            let of_unit = |record: &'_ Record| -> Option<(String, String, String, f64)> { Some((record.hash.clone(), record.dir.clone(), record.file.clone()?, record.built_ms)) };
            let told: Vec<_> = records.iter().filter_map(of_unit).collect();
            let units: Vec<Unit> = told.iter().map(|(hash, dir, file, built_ms)| Unit { hash, dir, file, built_ms: *built_ms }).collect();
            let used = dependency_use(&units);
            for record in &mut records {
                record.last_use = used.get(&record.hash).copied().unwrap_or(record.last_use);
            }
        }
        records
    }

    fn read_units(&mut self) {
        for record in self.records() {
            // Of two records with one hash the later stands in the earlier one's place.
            let at = self.by_hash.get(&record.hash).copied();
            let claimed = Claimed { record, files: Vec::new(), folders: Vec::new() };
            match at {
                Some(at) => self.units[at] = claimed,
                None => {
                    self.by_hash.insert(claimed.record.hash.clone(), self.units.len());
                    self.units.push(claimed);
                }
            }
        }
    }

    fn read_artifacts(&mut self, folder: &str) {
        let dir = join(self.profile, folder);
        if !is_folder(&dir) {
            return;
        }
        for entry in entries(&dir) {
            let path = join(&dir, &entry.name);
            let Some(found) = stat(&path).filter(|found| !found.is_link) else { continue };
            let unit = parse_name(&entry.name, Hash::Artifact).and_then(|named| self.by_hash.get(&named.hash).copied());
            let name = format!("{folder}/{}", entry.name);
            if found.is_dir {
                let size = self.folder_size(&path, newest_of(&path));
                match unit {
                    Some(unit) => self.units[unit].folders.push((path, size.freed)),
                    None => self.kept.push(Left { name, bytes: size.own, link: None, cargo: false }),
                }
                continue;
            }
            self.count(&weigh(std::iter::once(&found)));
            match unit {
                Some(unit) => self.units[unit].files.push((path, found)),
                None => self.kept.push(Left { name, bytes: found.size, link: (found.links > 1).then_some(found.id), cargo: false }),
            }
        }
    }

    /// What lies directly in the profile folder.
    fn read_top(&mut self) {
        for entry in entries(self.profile) {
            let path = join(self.profile, &entry.name);
            let Some(found) = stat(&path).filter(|found| !found.is_dir || !OWN_FOLDERS.contains(&entry.name.as_str())) else { continue };
            if found.is_dir {
                let size = self.folder_size(&path, newest_of(&path));
                self.kept.push(Left { name: entry.name, bytes: size.own, link: None, cargo: false });
                continue;
            }
            self.count(&weigh(std::iter::once(&found)));
            self.kept.push(Left { cargo: CARGO_FILE.is_match(&entry.name), name: entry.name, bytes: found.size, link: (found.links > 1).then_some(found.id) });
        }
    }

    fn read_sessions(&mut self) -> Vec<Item> {
        let root = join(self.profile, INCREMENTAL);
        let mut items = Vec::new();
        if !is_folder(&root) {
            return items;
        }
        for entry in entries(&root) {
            let path = join(&root, &entry.name);
            let name = format!("{INCREMENTAL}/{}", entry.name);
            if !entry.is_dir {
                self.kept.push(Left { name, bytes: stat(&path).map_or(0, |found| found.size), link: None, cargo: false });
                continue;
            }
            let last_use = newest_of(&path);
            let size = self.folder_size(&path, last_use);
            if parse_name(&entry.name, Hash::Incremental).is_some() {
                items.push(Item::new(Kind::Incremental, &entry.name, vec![path], size.freed, last_use));
            } else {
                self.kept.push(Left { name, bytes: size.own, link: None, cargo: false });
            }
        }
        items
    }
}

impl Claimed {
    fn item(self) -> Item {
        let Claimed { record, files, folders } = self;
        let written = files.iter().map(|(_, file)| file.modified_ms).fold(0.0, f64::max);
        let is_program = record.file.as_deref().is_some_and(|file| PROGRAM_UNIT.is_match(file));
        let bytes = weigh(files.iter().map(|(_, file)| file)).freed + folders.iter().map(|(_, freed)| freed).sum::<u64>();
        let paths = files.into_iter().map(|(path, _)| path).chain(folders.into_iter().map(|(path, _)| path)).chain([record.dir]).collect();
        let kind = if is_program { Kind::Test } else { Kind::Unit };
        Item::new(kind, &format!("{}-{}", record.name, record.hash), paths, bytes, record.last_use.max(written))
    }
}

/// Reads the profile folder; `before` are the sizes the last reading gave.
pub fn inventory(profile: &str, access_times: bool, before: &HashMap<String, Size>) -> Inventory {
    let mut reading = Reading {
        profile,
        access_times,
        before,
        sizes: Vec::new(),
        total: 0,
        linked: HashMap::new(),
        kept: Vec::new(),
        units: Vec::new(),
        by_hash: HashMap::new(),
    };
    if is_folder(&join(profile, FINGERPRINT)) {
        reading.read_units();
    }
    for folder in [DEPS, EXAMPLES, BUILD] {
        reading.read_artifacts(folder);
    }
    reading.read_top();
    let mut items = reading.read_sessions();
    let claimed: HashSet<u64> = reading.units.iter().flat_map(|unit| &unit.files).filter(|(_, file)| file.links > 1).map(|(_, file)| file.id).collect();
    items.extend(reading.units.into_iter().map(Claimed::item));
    let is_cargos = |left: &Left| left.cargo || left.link.is_some_and(|id| claimed.contains(&id));
    let kept = reading.kept.into_iter().map(|left| Kept { cargo: is_cargos(&left), name: left.name, bytes: left.bytes }).collect();
    Inventory { items, total: reading.total + reading.linked.values().sum::<u64>(), kept, sizes: reading.sizes }
}

/// A text that changes when anything was built into or removed from the profile.
pub fn profile_state(profile: &str) -> String {
    OWN_FOLDERS.map(|folder| ((modified_ms(&join(profile, folder)) + 0.5).floor() as i64).to_string()).join(" ")
}
