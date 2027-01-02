//! A link that fails on an undefined `anon.<hash>.llvm` symbol comes from stale incremental units: the sources compile. The
//! units of the crate whose objects ask for the symbol are cleared from the one profile folder the linker wrote to, and the
//! library made from them: cargo takes a library that is there for fresh, and would link it again.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use kit_base::guarded_delete::{is_plain_folder, remove_folder_beneath};
use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_broker::slots::build_slot_dir::slot_dir;
use kit_broker::slots::write_window::Place;
use kit_store::tool_writes::hash_of;
use regex::Regex;
use serde_json::{json, Value};

use crate::known_break::changed;

pub const FAILED: &str = "link failure (undefined anon.*.llvm symbol)";
/// Ends the message of a clearing that is worth another run of the command.
pub const SEND_AGAIN: &str = "Send the same command again.";
const MEMORY_DIR: &str = "stale-links";

fn fixed(source: &str) -> Regex {
    Regex::new(source).expect("fixed pattern")
}

static LINK_FAILED: LazyLock<Regex> = LazyLock::new(|| fixed(r"linking with `[^`]+` failed"));
/// As lld and as Microsoft's linker say it.
static UNDEFINED: LazyLock<Regex> = LazyLock::new(|| fixed(r"(?:undefined symbol:|unresolved external symbol) \S+"));
static STALE_SYMBOL: LazyLock<Regex> = LazyLock::new(|| fixed(r" anon\.[0-9a-f]+\.\d+\.llvm\."));
static LIBRARY: LazyLock<Regex> = LazyLock::new(|| fixed(r"\b(lib(\w+)-[0-9a-f]{16}\.rlib)\("));
static OBJECT: LazyLock<Regex> = LazyLock::new(|| fixed(r#"\b(\w+)-[0-9a-f]{16}\.[^\\/:()"]*rcgu\.o\b"#));
/// The linker's output, or the file of symbols the compiler writes beside it.
static WRITES_TO: LazyLock<Regex> = LazyLock::new(|| {
    fixed(r#""(?:/OUT:|-o" ")([^"]+?)[\\/]+(?:deps|examples)[\\/]+[^"\\/]+"|"([^"]+?)[\\/]+(?:deps|examples)[\\/]+rustc\w+[\\/]+symbols\.o""#)
});

pub fn is_link_failure(line: &str) -> bool {
    LINK_FAILED.is_match(line)
}

/// What a line of a linker says that [`Stale::of`] reads.
pub fn said_by_linker(line: &str) -> Option<String> {
    if let Some(folder) = WRITES_TO.find(line) {
        return Some(folder.as_str().to_string());
    }
    let undefined = UNDEFINED.find(line);
    if undefined.is_none() && !line.contains(">>>") {
        return None;
    }
    let asks = LIBRARY.find(line).or_else(|| OBJECT.find(line));
    if undefined.is_none() && asks.is_none() {
        return None;
    }
    let shown = [undefined.is_none().then_some(">>>"), asks.map(|found| found.as_str()), undefined.map(|found| found.as_str())];
    Some(shown.into_iter().flatten().collect::<Vec<_>>().join(" "))
}

/// A crate whose objects ask for a symbol nothing defines.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asking {
    name: String,
    /// The library files that hold the objects; none for those of the program that was linked.
    libraries: Vec<String>,
}

/// What a failed link leaves in doubt.
#[derive(Debug, PartialEq, Eq)]
pub struct Stale {
    /// The profile folder the linker wrote below, as it named it.
    folder: Option<String>,
    crates: Vec<Asking>,
}

/// The build that holds the folder it compiles into.
pub struct Held<'a> {
    /// The target folder, or the build folder where that is another.
    pub objects: &'a str,
    /// What the build compiles.
    pub scope: &'a [String],
    pub began_ms: i64,
    pub at: Place<'a>,
}

fn asking(line: &str) -> Option<Asking> {
    if let Some(found) = LIBRARY.captures(line) {
        return Some(Asking { name: found[2].to_string(), libraries: vec![found[1].to_string()] });
    }
    OBJECT.captures(line).map(|found| Asking { name: found[1].to_string(), libraries: Vec::new() })
}

impl Stale {
    /// `None` when the output shows no such failure.
    pub fn of(log: &str) -> Option<Stale> {
        let (mut in_link, mut is_stale, mut shown) = (false, false, false);
        let mut folder: Option<String> = None;
        let mut found = Stale { folder: None, crates: Vec::new() };
        for line in log.lines() {
            if is_link_failure(line) {
                (in_link, is_stale, folder) = (true, false, None);
            }
            if !in_link {
                continue;
            }
            if let Some(named) = WRITES_TO.captures(line).and_then(|named| named.get(1).or(named.get(2))) {
                folder = Some(named.as_str().replace("\\\\", "\\"));
                continue;
            }
            let undefined = UNDEFINED.is_match(line);
            if undefined {
                is_stale = STALE_SYMBOL.is_match(line);
                shown |= is_stale;
            }
            if !is_stale || !(undefined || line.contains(">>>")) {
                continue;
            }
            let Some(one) = asking(line) else { continue };
            // One build writes to one folder; what another names is not its own.
            if found.crates.is_empty() {
                found.folder = folder.clone();
            }
            if found.folder != folder {
                continue;
            }
            // A crate asks by its library and by its own test program: one clearing is for all of them.
            match found.crates.iter_mut().find(|known| known.name == one.name) {
                Some(known) => known.libraries.extend(one.libraries),
                None => found.crates.push(one),
            }
        }
        for one in &mut found.crates {
            one.libraries.sort();
            one.libraries.dedup();
        }
        shown.then_some(found)
    }

    /// Clears the crates from the folder they were linked in: what went, or why nothing did.
    fn clear(&self, held: &Held) -> Result<String, String> {
        if self.crates.is_empty() {
            return Err("the output names no crate that asks for the symbol".into());
        }
        let named = self.folder.as_deref().ok_or("the output does not say where the linker wrote")?;
        let profile = profile_of(held.objects, named)?;
        let _locks = locks_of(&profile)?;
        let (mut units, mut libraries, mut names, mut left) = (0, 0, Vec::new(), Vec::new());
        for one in &self.crates {
            let memory = memory_of(held.at, &profile, one);
            if was_cleared(&memory, held.scope) {
                left.push(format!("{} was cleared for this before and no source has been written since, so its kept units are not the cause", one.name));
                continue;
            }
            let (gone, gone_libraries, why) = clear_one(&profile, one);
            units += gone;
            libraries += gone_libraries;
            if gone > 0 || gone_libraries > 0 {
                names.push(one.name.clone());
                // What stayed may be the cause, so only a whole clearing is not repeated.
                if why.is_empty() {
                    remember(held.at, &memory, held.began_ms);
                }
            }
            left.extend(why);
        }
        if names.is_empty() {
            return Err(left.join("; "));
        }
        let left = if left.is_empty() { String::new() } else { format!(" Left: {}.", left.join("; ")) };
        Ok(format!(
            "the sources compile, the units kept from earlier builds are stale. Cleared {units} incremental unit(s) and {libraries} librar{} of {} in {}.{left}",
            if libraries == 1 { "y" } else { "ies" },
            names.join(", "),
            profile.display()
        ))
    }
}

/// The real folder of the profile the linker named as `named`, when it is one of the target folder `objects` itself or of a
/// platform's folder in it. The profile folder may be a link, which is followed here and nowhere below.
fn profile_of(objects: &str, named: &str) -> Result<PathBuf, String> {
    let real = |path: &Path| path.to_str().and_then(jspath::realpath);
    let folder = Path::new(named);
    let ours = real(Path::new(objects)).ok_or_else(|| format!("the target folder {objects} cannot be read"))?;
    let is_ours = |dir: Option<&Path>| dir.and_then(real).is_some_and(|dir| dir == ours);
    let above = folder.parent();
    let is_of_a_platform = || above.is_some_and(|dir| is_plain_folder(dir) && is_ours(dir.parent()));
    if folder.file_name().is_none() || !(is_ours(above) || is_of_a_platform()) {
        return Err(format!("the linker wrote below {named}, which is no profile folder of {objects}"));
    }
    real(folder).map(PathBuf::from).filter(|dir| dir.is_dir()).ok_or_else(|| format!("{named} cannot be read"))
}

/// Cargo's own locks of the profile folder, held while it is cleared.
fn locks_of(profile: &Path) -> Result<Vec<File>, String> {
    let is_lock = |path: &PathBuf| {
        let name = name_of(path);
        name.starts_with(".cargo") && name.ends_with("lock")
    };
    let lock = |path: PathBuf| {
        let file = local_files::open(&path.to_string_lossy()).map_err(|why| format!("{}: {why}", path.display()))?;
        match file.try_lock() {
            Ok(()) => Ok(file),
            Err(TryLockError::WouldBlock) => Err(format!("another cargo uses {}", profile.display())),
            Err(TryLockError::Error(why)) => Err(format!("{}: {why}", path.display())),
        }
    };
    entries(profile).into_iter().filter(is_lock).map(lock).collect()
}

/// Clears one crate: how many units and libraries went, and what stayed. A library with no units there was not made from any,
/// so it stays; one that cannot be deleted keeps its units, since cargo would link it again all the same.
fn clear_one(profile: &Path, one: &Asking) -> (usize, usize, Vec<String>) {
    let (incremental, built) = (profile.join("incremental"), profile.join("deps"));
    let stays = |why: String| (0, 0, vec![why]);
    if let Some(linked) = [&incremental, &built].into_iter().find(|dir| local_files::exists(&dir.to_string_lossy()) && !is_plain_folder(dir)) {
        return stays(format!("{} is a link", linked.display()));
    }
    let is_of_it = |unit: &PathBuf| name_of(unit).rsplit_once('-').is_some_and(|(owner, _)| owner == one.name);
    let units: Vec<PathBuf> = entries(&incremental).into_iter().filter(is_of_it).collect();
    if units.is_empty() {
        return stays(format!("{} has no units kept there", one.name));
    }
    let mut gone_libraries = 0;
    for file in one.libraries.iter().map(|name| built.join(name)).filter(|file| local_files::exists(&file.to_string_lossy())) {
        if let Err(why) = std::fs::remove_file(&file) {
            return (0, gone_libraries, vec![format!("{} cannot be deleted: {why}", file.display())]);
        }
        gone_libraries += 1;
    }
    let (mut gone, mut left) = (0, Vec::new());
    for unit in &units {
        match remove_folder_beneath(profile, unit) {
            Ok(()) => gone += 1,
            Err(why) => left.push(why.to_string()),
        }
    }
    (gone, gone_libraries, left)
}

/// Where it is kept that these libraries of a crate were cleared from a profile folder.
fn memory_of(at: Place, profile: &Path, one: &Asking) -> PathBuf {
    let key = hash_of(format!("{}|{}|{}", profile.display(), one.name, one.libraries.join("|")).as_bytes());
    PathBuf::from(jspath::join(Style::native(), &[&slot_dir(at.env), MEMORY_DIR, &format!("{key}.json")]))
}

fn was_cleared(memory: &Path, scope: &[String]) -> bool {
    let record: Option<Value> = local_files::read(&memory.to_string_lossy()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
    record.and_then(|record| record["at"].as_i64()).is_some_and(|at| !changed(scope, &[], at))
}

fn remember(at: Place, memory: &Path, began_ms: i64) {
    let dir = jspath::join(Style::native(), &[&slot_dir(at.env), MEMORY_DIR]);
    // Without the record the same crate is cleared once more.
    let _ = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(memory, json!({ "at": began_ms }).to_string()));
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    local_files::entries(&dir.to_string_lossy()).into_iter().flatten().map(|entry| entry.path()).collect()
}

/// Clears what the failed link in `log` leaves in doubt and says so, with `then` behind it where something went.
pub fn heal(log: &str, held: &Held, then: &str) {
    let Some(stale) = Stale::of(log) else { return };
    match stale.clear(held) {
        Ok(cleared) => eprintln!("[build-budget] {FAILED}: {cleared} {then}"),
        Err(why) => eprintln!("[build-budget] {FAILED}: nothing was cleared: {why}."),
    }
}

/// Whether a build runner that cleared stale units says in `log` that the command is worth another run.
pub fn asks_again(log: &str) -> bool {
    let start = format!("[build-budget] {FAILED}: ");
    log.lines().any(|line| line.starts_with(&start) && line.trim_end().ends_with(SEND_AGAIN))
}

#[cfg(test)]
#[path = "stale_link_tests.rs"]
mod tests;
