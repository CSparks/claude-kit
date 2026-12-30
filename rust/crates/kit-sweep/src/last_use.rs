//! When cargo last used a compiled unit.
//!
//! Every build, one that compiles nothing included, reads `.fingerprint/<package>-<hash>/<unit>` of each unit it uses and of no
//! other, so that file's access time is the last use. On a drive without access times a unit was used when something that
//! depends on it was built.

use std::collections::HashMap;
use std::fs::{File, FileTimes};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

use regex::Regex;

use crate::stat::{join, stat};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const MS_PER_MINUTE: f64 = 60_000.0;
/// Two hex digits for each byte of a fingerprint.
const HEX_LENGTH: usize = 2 * size_of::<u64>();
static DEPS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""deps":\[((?:\[[^\]]*\],?)*)\]"#).expect("fixed pattern"));
static DEP_FINGERPRINT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r",(\d+)\]").expect("fixed pattern"));

/// A folder of the probe's own; it is gone with the value, and the folder it was made in keeps its times: they say when that was
/// last built into.
struct Probe<'a> {
    dir: &'a str,
    times: FileTimes,
    scratch: String,
}

#[cfg(windows)]
fn open_folder(dir: &str) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES};
    std::fs::OpenOptions::new().access_mode(FILE_WRITE_ATTRIBUTES).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(dir)
}

#[cfg(not(windows))]
fn open_folder(dir: &str) -> std::io::Result<File> {
    File::open(dir)
}

impl<'a> Probe<'a> {
    fn in_folder(dir: &'a str) -> std::io::Result<Probe<'a>> {
        let own = std::fs::metadata(dir)?;
        let times = FileTimes::new().set_accessed(own.accessed()?).set_modified(own.modified()?);
        let tag = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_nanos());
        let scratch = join(dir, &format!(".claude-kit-access-{}-{tag}", std::process::id()));
        std::fs::create_dir(&scratch)?;
        Ok(Probe { dir, times, scratch })
    }

    fn moves(&self) -> Option<bool> {
        let file = join(&self.scratch, "probe");
        std::fs::write(&file, "x").ok()?;
        // Read once after its last write already, as a unit in use is: a drive that notes only the first read after a write
        // fails here.
        let now = SystemTime::now();
        let times = FileTimes::new().set_accessed(now - DAY / 2).set_modified(now - DAY);
        File::options().write(true).open(&file).ok()?.set_times(times).ok()?;
        std::fs::read(&file).ok()?;
        let now_ms = now.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_millis() as f64;
        Some(stat(&file)?.accessed_ms > now_ms - MS_PER_MINUTE)
    }
}

impl Drop for Probe<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.scratch);
        let _ = open_folder(self.dir).and_then(|folder| folder.set_times(self.times));
    }
}

/// Whether reading a file on the drive of `dir` moves its access time, `None` when that could not be tried.
pub fn access_times_work(dir: &str) -> Option<bool> {
    Probe::in_folder(dir).ok()?.moves()
}

pub struct Unit<'a> {
    pub hash: &'a str,
    /// Its `.fingerprint` folder and the file in it that cargo reads.
    pub dir: &'a str,
    pub file: &'a str,
    pub built_ms: f64,
}

fn read(path: &str) -> String {
    std::fs::read(path).map_or_else(|_| String::new(), |bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Cargo writes a unit's fingerprint as the hex of its bytes, the lowest first, and names it in a dependent's record as a
/// decimal number.
fn as_hex(decimal: &str) -> Option<String> {
    Some(decimal.parse::<u64>().ok()?.to_le_bytes().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// For each hash the newest build of anything that depends on the unit, itself included. It reads the files, so it is for drives
/// whose access times tell nothing.
pub fn dependency_use(units: &[Unit]) -> HashMap<String, f64> {
    let mut by_fingerprint: HashMap<String, &str> = HashMap::new();
    let mut needed: HashMap<&str, Vec<String>> = HashMap::new();
    for unit in units {
        let record = read(&join(unit.dir, &format!("{}.json", unit.file)));
        let list = DEPS.captures(&record).map_or_else(String::new, |found| found[1].to_string());
        by_fingerprint.insert(read(&join(unit.dir, unit.file)).trim().chars().take(HEX_LENGTH).collect(), unit.hash);
        needed.insert(unit.hash, DEP_FINGERPRINT.captures_iter(&list).filter_map(|found| as_hex(&found[1])).collect());
    }
    let mut used: HashMap<String, f64> = units.iter().map(|unit| (unit.hash.to_string(), unit.built_ms)).collect();
    let mut newest_first: Vec<&Unit> = units.iter().collect();
    newest_first.sort_by(|a, b| b.built_ms.total_cmp(&a.built_ms));
    for unit in newest_first {
        let mut queue = vec![unit.hash];
        while let Some(at) = queue.pop() {
            for dep in needed.get(at).into_iter().flatten().filter_map(|print| by_fingerprint.get(print).copied()) {
                let known = used.entry(dep.to_string()).or_insert(f64::NEG_INFINITY);
                if *known < unit.built_ms {
                    *known = unit.built_ms;
                    queue.push(dep);
                }
            }
        }
    }
    used
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_was_used_when_its_newest_dependent_was_built() {
        let root = std::env::temp_dir().join(format!("kit-sweep-use-{}", std::process::id())).to_string_lossy().into_owned();
        let hex = |print: u64| as_hex(&print.to_string()).unwrap();
        let records: [(&str, u64, &[u64], f64); 4] = [("app", 1, &[2], 100.0), ("lib", 2, &[3], 30.0), ("base", 3, &[], 40.0), ("old", 4, &[], 40.0)];
        let dirs: Vec<String> = records.iter().map(|(name, ..)| join(&root, name)).collect();
        for ((_, print, deps, _), dir) in records.iter().zip(&dirs) {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(join(dir, "lib"), hex(*print)).unwrap();
            let deps: Vec<String> = deps.iter().map(|dep| format!("[1,\"d\",false,{dep}]")).collect();
            std::fs::write(join(dir, "lib.json"), format!("{{\"deps\":[{}]}}", deps.join(","))).unwrap();
        }
        let units: Vec<Unit> = records.iter().zip(&dirs).map(|((name, _, _, built_ms), dir)| Unit { hash: name, dir, file: "lib", built_ms: *built_ms }).collect();
        let used = dependency_use(&units);
        assert_eq!(["app", "lib", "base", "old"].map(|name| used[name]), [100.0, 100.0, 100.0, 40.0]);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(access_times_work(&root), None);
    }
}
