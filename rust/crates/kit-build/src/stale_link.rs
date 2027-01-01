//! A link that fails on an undefined `anon.<hash>.llvm` symbol comes from stale incremental units: the sources compile. The
//! units of the crates concerned are cleared, and the libraries made from them: cargo takes a library that is there for
//! fresh, and would link it again.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use kit_base::guarded_delete::{is_plain_folder, remove_folder_beneath};
use regex::Regex;

pub const FAILED: &str = "link failure (undefined anon.*.llvm symbol)";

fn fixed(source: &str) -> Regex {
    Regex::new(source).expect("fixed pattern")
}

static LINK_FAILED: LazyLock<Regex> = LazyLock::new(|| fixed(r"linking with `[^`]+` failed"));
/// As lld and as Microsoft's linker say it.
static UNDEFINED: LazyLock<Regex> = LazyLock::new(|| fixed(r"(?:undefined symbol:|unresolved external symbol) anon\.[0-9a-f]+\.\d+\.llvm\."));
static NOT_COMPILED: LazyLock<Regex> = LazyLock::new(|| fixed(r#"could not compile `([^`]+)`(?: \([a-z]+ "([^"]+)"\))?"#));
static LINKED_CRATE: LazyLock<Regex> = LazyLock::new(|| fixed(r"\blib(\w+)-[0-9a-f]{16}\.rlib\("));
static LIBRARY: LazyLock<Regex> = LazyLock::new(|| fixed(r"^lib(\w+)-[0-9a-f]{16}\.rlib$"));

fn is_crate_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn plain(name: &str) -> String {
    name.replace('-', "_")
}

/// What a line of a linker says that [`Stale::of`] reads.
pub fn said_by_linker(line: &str) -> Option<String> {
    let found: Vec<&str> = UNDEFINED.find_iter(line).chain(LINKED_CRATE.find_iter(line)).map(|found| found.as_str()).collect();
    (!found.is_empty()).then(|| found.join("\n"))
}

/// The crates a failed link leaves in doubt.
#[derive(Debug, PartialEq, Eq)]
pub struct Stale {
    /// The libraries the linker names.
    libraries: Vec<String>,
    /// Those, then the package and the target that did not link.
    units: Vec<String>,
}

impl Stale {
    /// `None` when the output shows no such failure, or a name no crate has.
    pub fn of(log: &str) -> Option<Stale> {
        if !LINK_FAILED.is_match(log) || !UNDEFINED.is_match(log) {
            return None;
        }
        let mut libraries: Vec<String> = Vec::new();
        for found in LINKED_CRATE.captures_iter(log) {
            if !libraries.iter().any(|name| *name == found[1]) {
                libraries.push(found[1].to_string());
            }
        }
        let mut units = libraries.clone();
        for name in NOT_COMPILED.captures_iter(log).flat_map(|found| [found.get(1), found.get(2)]).flatten() {
            if !is_crate_name(name.as_str()) {
                return None;
            }
            if !units.iter().any(|unit| unit == name.as_str()) {
                units.push(name.as_str().to_string());
            }
        }
        Some(Stale { libraries, units })
    }

    pub fn names_none(&self) -> bool {
        self.units.is_empty()
    }

    pub fn names(&self) -> String {
        self.units.join(", ")
    }

    /// Removes the incremental units and the libraries from the checked folder `target`, which no other build may use: how
    /// many units went, and why others stayed. What a link stands for is neither listed nor removed.
    pub fn clear(&self, target: &str) -> (usize, Vec<String>) {
        let units: Vec<String> = self.units.iter().map(|name| plain(name)).collect();
        let is_stale = |unit: &PathBuf| {
            let name = name_of(unit);
            units.contains(&plain(name.rsplit_once('-').map_or(&name, |(owner, _)| owner)))
        };
        let is_library = |file: &PathBuf| LIBRARY.captures(&name_of(file)).is_some_and(|found| self.libraries.iter().any(|name| *name == found[1]));
        let (mut removed, mut kept) = (0, Vec::new());
        for profile in entries(Path::new(target)).into_iter().filter(|profile| is_plain_folder(profile)) {
            let (incremental, built) = (profile.join("incremental"), profile.join("deps"));
            if is_plain_folder(&incremental) {
                for unit in entries(&incremental).iter().filter(|unit| is_stale(unit)) {
                    match remove_folder_beneath(Path::new(target), unit) {
                        Ok(()) => removed += 1,
                        Err(why) => kept.push(why.to_string()),
                    }
                }
            } else if incremental.exists() {
                kept.push(format!("{} is a link", incremental.display()));
            }
            if is_plain_folder(&built) {
                let failed = entries(&built).into_iter().filter(is_library).filter_map(|file| std::fs::remove_file(&file).err().map(|why| format!("{}: {why}", file.display())));
                kept.extend(failed);
            }
        }
        (removed, kept)
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()).collect()
}

/// Clears what the failed link in `log` leaves in doubt from `target`, held by this build, and says so.
pub fn heal(log: &str, target: &str) {
    let Some(stale) = Stale::of(log).filter(|stale| !stale.names_none()) else { return };
    let (removed, kept) = stale.clear(target);
    let left = kept.first().map_or(String::new(), |first| format!("; left {} ({first})", kept.len()));
    eprintln!("[build-budget] {FAILED}: the sources compile, the units kept from earlier builds are stale. Cleared {removed} of {}, and the libraries made from them{left}. Send the same command again.", stale.names());
}

#[cfg(test)]
mod tests {
    use super::*;

    const LLD: &str = "error: linking with `rust-lld.exe` failed: exit code: 1\n  = note: rust-lld: error: undefined symbol: anon.abb7.38.llvm.1001\n          >>> referenced by mod.rs:825\n          >>>               librg_worldgen-87ad9e6a956a3017.rlib(rg_worldgen-87ad9e6a956a3017.a0p4.rcgu.o):(x)\nerror: could not compile `rg-worldgen` (test \"segments_floors\") due to 1 previous error\n";

    #[test]
    fn the_linkers_lines_name_the_crates() {
        let names = |log: &str| Stale::of(log).map(|stale| (stale.libraries.join(" "), stale.names()));
        assert_eq!(names(LLD), Some(("rg_worldgen".into(), "rg_worldgen, rg-worldgen, segments_floors".into())));
        let microsofts = "error: linking with `link.exe` failed: exit code: 1120\n  = note: libone-0123456789abcdef.rlib(one.rcgu.o) : error LNK2019: unresolved external symbol anon.0a.7.llvm.9 referenced in function x\n";
        assert_eq!(names(microsofts), Some(("one".into(), "one".into())));
        assert_eq!(names(&LLD.replace("anon.abb7.38.llvm.1001", "sqlite3_open")), None, "a symbol the sources ask for");
        assert_eq!(names("error[E0308]: mismatched types\nerror: could not compile `a`"), None);
        let pieces: Vec<String> = LLD.lines().filter_map(said_by_linker).collect();
        assert_eq!(pieces, ["undefined symbol: anon.abb7.38.llvm.", "librg_worldgen-87ad9e6a956a3017.rlib("]);
    }
}
