//! Whether a build folder is in use now, and by what.
//!
//! Only the folder in use is named: by the target folder of a build's hold, by a compiler's `--out-dir`, or by a path on a cargo
//! command line. A hold that names no target folder covers every build folder of the project it was started in. A cargo that
//! nothing here can place spares no folder by itself, as a clearing takes cargo's own lock on each folder first. Without the
//! list of processes or the holds nothing can be ruled out, so every folder counts as in use.

use kit_base::command_lines;
use kit_base::jstext;
use kit_broker::js_value;
use kit_broker::lock::{hostname, pid_alive, read_lock};
use kit_broker::slots::build_slot_dir::queue_dir;
use kit_broker::slots::build_slot_store::{alive, read_rec, SLOT_PREFIX};
use serde_json::Value;

use crate::stat::{exists, join, listed};
use crate::survey::Folder;

const CARGO: [&str; 2] = ["cargo", "cargo-nextest"];
const COMPILERS: [&str; 5] = ["cargo", "cargo-nextest", "rustc", "rustdoc", "clippy-driver"];
const HALF_WRITTEN: &str = "tmp-";

/// One path in one form, whatever its separators and letter case.
pub fn comparable(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

pub fn within(path: &str, dir: &str) -> bool {
    let (path, dir) = (comparable(path), comparable(dir));
    path.strip_prefix(&dir).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// A text as steps of a path, so that a path in it is found whole and not as the start of a longer one.
fn spaced(text: &str) -> String {
    let steps = comparable(text).replace(|c: char| matches!(c, '"' | '\'' | '=') || jstext::is_space(c), "/");
    format!("/{steps}/")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    /// The program's name without `.exe`.
    pub name: String,
    pub file: String,
    words: String,
}

impl Process {
    pub fn new(pid: u32, name: &str, file: &str, line: &str) -> Process {
        let cut = name.len().saturating_sub(".exe".len());
        let plain = name.get(cut..).filter(|end| end.eq_ignore_ascii_case(".exe")).map_or(name, |_| &name[..cut]);
        Process { pid, name: plain.to_string(), file: file.to_string(), words: spaced(line) }
    }

    fn is_one_of(&self, names: &[&str]) -> bool {
        names.iter().any(|name| self.name.eq_ignore_ascii_case(name))
    }

    fn names(&self, dir: &str) -> bool {
        self.words.contains(&spaced(dir))
    }
}

/// Every running process, `None` when they cannot be listed.
pub fn processes() -> Option<Vec<Process>> {
    let all = command_lines::running()?;
    Some(all.iter().map(|one| Process::new(one.pid, &one.name, &one.file, &one.line)).collect())
}

/// The live holds of the build budget and the builds that wait, `None` when one cannot be read. It deletes no dead record.
pub fn budget_holds(dir: &str) -> Option<Vec<Value>> {
    if !exists(dir) {
        return Some(Vec::new());
    }
    let queue = queue_dir(dir);
    let paths_in = |dir: &str, takes: &dyn Fn(&str) -> bool| -> Option<Vec<String>> {
        Some(listed(dir)?.iter().filter(|entry| takes(&entry.name)).map(|entry| join(dir, &entry.name)).collect())
    };
    let mut paths = paths_in(dir, &|name| name.starts_with(SLOT_PREFIX))?;
    if exists(&queue) {
        paths.extend(paths_in(&queue, &|name| !name.starts_with(HALF_WRITTEN))?);
    }
    let mut holds = Vec::new();
    for path in paths {
        let record = read_rec(&path);
        if record.is_none() && exists(&path) {
            return None;
        }
        holds.extend(record.filter(|record| alive(Some(record))));
    }
    Some(holds)
}

/// What a look at the machine finds; `None` for what cannot be read.
#[derive(Clone, Debug, Default)]
pub struct Look {
    pub processes: Option<Vec<Process>>,
    pub holds: Option<Vec<Value>>,
}

fn is_broker_locked(dir: &str) -> bool {
    let lock = join(&join(dir, "broker"), "broker.lock");
    if !exists(&lock) {
        return false;
    }
    read_lock(&lock).is_none_or(|held| held["host"].as_str() != Some(&hostname()) || held["pid"].as_i64().is_some_and(pid_alive))
}

/// Why the folder is in use.
pub fn in_use(folder: &Folder, look: &Look) -> Option<String> {
    let Some(processes) = &look.processes else { return Some("the process list could not be read".to_string()) };
    let Some(holds) = &look.holds else { return Some("the build budget could not be read".to_string()) };
    let named = |hold: &Value, key: &str| hold[key].as_str().filter(|text| !text.is_empty()).map(str::to_string);
    let holds_it = |hold: &&Value| match named(hold, "targetDir") {
        Some(target) => std::iter::once(target).chain(named(hold, "buildDir")).any(|path| folder.paths.iter().any(|dir| within(&path, dir))),
        None => named(hold, "cwd").is_some_and(|cwd| within(&cwd, &folder.repo)),
    };
    if let Some(hold) = holds.iter().find(holds_it) {
        return Some(format!("a build is using it (pid {})", hold.get("pid").map_or_else(|| "undefined".to_string(), js_value::string)));
    }
    let builds_it = |process: &&Process| {
        (process.is_one_of(&COMPILERS) && folder.paths.iter().any(|dir| process.names(dir))) || (process.is_one_of(&CARGO) && process.names(&folder.repo))
    };
    if let Some(build) = processes.iter().find(builds_it) {
        return Some(format!("{} is running against it (pid {})", build.name, build.pid));
    }
    is_broker_locked(folder.dir()).then(|| "a build broker holds it".to_string())
}

/// The program files that run out of the folder.
pub fn programs_in<'a>(folder: &Folder, look: &'a Look) -> Vec<&'a str> {
    let runs_there = |process: &&Process| !process.file.is_empty() && folder.paths.iter().any(|dir| within(&process.file, dir));
    look.processes.iter().flatten().filter(runs_there).map(|process| process.file.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discover::BuildDir;
    use serde_json::json;

    fn folder(name: &str) -> Folder {
        let repo = format!("/Users/me/dev/{name}");
        let dir = format!("{repo}/target");
        let build = BuildDir { dir: dir.clone(), primary: true, cargo: true, profiles: Vec::new(), lanes: Vec::new() };
        Folder { build, real: dir.clone(), project: name.to_string(), repo, hold: None, in_cargo_folder: false, holds_spared: false, paths: vec![dir] }
    }

    #[test]
    fn a_program_or_a_hold_marks_its_own_folder_and_no_other() {
        let of = |processes: Vec<Process>, holds: Vec<Value>| Look { processes: Some(processes), holds: Some(holds) };
        let split = of(vec![], vec![json!({"targetDir": "other", "buildDir": "/Users/me/dev/app/target", "pid": 9})]);
        assert!(in_use(&folder("app"), &split).is_some());
        let compiles = of(vec![Process::new(12, "RUSTC.EXE", "", r"rustc --crate-name x --out-dir \Users\me\dev\app\target\debug\deps")], Vec::new());
        assert_eq!(in_use(&folder("app"), &compiles).as_deref(), Some("RUSTC is running against it (pid 12)"));
        assert_eq!((in_use(&folder("ap"), &compiles), in_use(&folder("other"), &compiles)), (None, None));
        let tests = of(vec![Process::new(13, "cargo", "", "cargo test --manifest-path=\"/Users/me/dev/app/Cargo.toml\"")], Vec::new());
        assert!(in_use(&folder("app"), &tests).is_some() && in_use(&folder("other"), &tests).is_none());
        let editor = of(vec![Process::new(14, "code", "", "code /Users/me/dev/app/target")], Vec::new());
        assert_eq!(in_use(&folder("app"), &editor), None);
        for hold in [json!({ "pid": 9, "targetDir": "/users/me/dev/app/target/debug" }), json!({ "pid": 9, "cwd": "/Users/me/dev/app/crates/x" })] {
            let held = of(Vec::new(), vec![hold]);
            assert_eq!((in_use(&folder("app"), &held).as_deref(), in_use(&folder("other"), &held)), (Some("a build is using it (pid 9)"), None));
        }
    }

    #[test]
    fn what_cannot_be_read_counts_as_in_use() {
        let known = Look { processes: Some(Vec::new()), holds: Some(Vec::new()) };
        assert_eq!(in_use(&folder("app"), &known), None);
        assert!(in_use(&folder("app"), &Look { processes: None, ..known.clone() }).is_some());
        assert!(in_use(&folder("app"), &Look { holds: None, ..known }).is_some());
        let dir = std::env::temp_dir().join(format!("kit-sweep-holds-{}", std::process::id()));
        let slots = dir.to_string_lossy().into_owned();
        assert_eq!(budget_holds(&slots), Some(Vec::new()), "no folder, no holds");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("slot-1"), "{ half a rec").unwrap();
        assert_eq!(budget_holds(&slots), None);
        assert!(dir.join("slot-1").exists(), "a sweep only reads");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(processes().unwrap().iter().any(|process| process.pid == std::process::id()));
    }
}
