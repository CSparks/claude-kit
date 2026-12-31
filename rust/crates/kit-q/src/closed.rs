//! `--clean-room`: a search that leaves out the files a project declares closed, `closed_paths` in its `.ai/config.yml`
//! (scripts/q-closed.mjs). Paths are compared absolute and resolved, so a folder is closed under each of its names.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::rc::Rc;

use kit_base::jspath;
use kit_base::local_path::LocalPath;
use kit_store::config::closed_paths;
use kit_store::exclusions::glob_to_regexp;
use regex::Regex;

use crate::ctx::{dirname, join, Ctx};
use crate::filter::is_glob;
use crate::row::Row;

/// What one entry of the list closes: the path it names and everything under it.
enum Closed {
    Path(String),
    Glob(Option<Regex>),
}

impl Closed {
    fn closes(&self, path: &str) -> bool {
        let mut at = path;
        while !at.is_empty() {
            let is_closed = match self {
                Closed::Path(closed) => at == closed,
                Closed::Glob(pattern) => pattern.as_ref().is_some_and(|pattern| pattern.is_match(at.strip_prefix('/').unwrap_or(at))),
            };
            if is_closed {
                return true;
            }
            at = at.rfind('/').map_or("", |slash| &at[..slash]);
        }
        false
    }
}

pub struct Room {
    tests: Vec<Closed>,
    names: String,
    /// The folders of the paths asked for, resolved.
    folders: RefCell<HashMap<String, String>>,
    ctx: Rc<Ctx>,
}

/// Forward-slashed, case-folded where the disk ignores case.
fn folded(path: &str) -> String {
    let slashed = jspath::slashed(path).trim_end_matches('/').to_string();
    if cfg!(windows) { slashed.to_lowercase() } else { slashed }
}

/// A part of a path that is there and cannot be resolved, so its other names are not known.
struct Unresolved(String);

/// The full path `at` with its existing part resolved (links, short names, letter case), folded. Only what does not exist
/// keeps the name it was given, a wildcard and what is after it among them.
fn canonical(at: &str) -> Result<String, Unresolved> {
    let mut at = at.to_string();
    let mut tail: Vec<String> = Vec::new();
    loop {
        let whole = |at: &str| folded(&join(&std::iter::once(at).chain(tail.iter().rev().map(String::as_str)).collect::<Vec<_>>()));
        let part = LocalPath::full(&at).ok_or_else(|| Unresolved(at.clone()))?;
        if let Some(real) = part.real() {
            return Ok(whole(real.as_str()));
        }
        // Windows refuses to look such a name up, so it does not answer that nothing is there.
        let is_pattern = cfg!(windows) && is_glob(&at);
        let is_missing = is_pattern || part.symlink_metadata().is_err_and(|why| matches!(why.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory));
        if !is_missing {
            return Err(Unresolved(at));
        }
        let Some(folder) = part.parent() else { return Ok(whole(&at)) };
        tail.push(part.name().to_string());
        at = folder.to_string();
    }
}

/// What the entry `path`, a full one, closes. The parts from its first wildcard on are a pattern, no name on the disk.
fn closed_by(path: &str) -> Result<Closed, Unresolved> {
    let mut fixed = path.to_string();
    while is_glob(&fixed) && dirname(&fixed) != fixed {
        fixed = dirname(&fixed);
    }
    let pattern = path.get(fixed.len()..).unwrap_or_default().trim_start_matches(['/', '\\']);
    let fixed = canonical(&fixed)?;
    Ok(if pattern.is_empty() { Closed::Path(fixed) } else { Closed::Glob(glob_to_regexp(&folded(&format!("{fixed}/{pattern}")))) })
}

fn distinct<'a>(names: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    names.fold(Vec::new(), |mut all, name| {
        if !all.contains(&name) {
            all.push(name);
        }
        all
    })
}

impl Room {
    /// The room for a search over `roots`, whose lists add up; a refusal when none of them has one, or when an entry cannot
    /// be resolved: what it closes could be read under another name.
    pub fn open(ctx: &Rc<Ctx>, roots: &[&str]) -> Result<Room, Row> {
        let mut tests = Vec::new();
        let mut entries = Vec::new();
        for root in distinct(roots.iter().copied().filter(|root| !root.is_empty())) {
            for entry in closed_paths(root) {
                let closed = canonical(&ctx.resolve(root)).and_then(|root| closed_by(&ctx.resolve_in(&root, &entry)));
                tests.push(closed.map_err(|Unresolved(part)| {
                    Row::stopped(format!("clean room: refused. The entry {entry} of closed_paths cannot be resolved at {part}, so nothing was searched."))
                })?);
                entries.push(entry);
            }
        }
        if tests.is_empty() {
            return Err(Row::stopped("clean room: refused. This project declares no closed_paths in .ai/config.yml, so nothing was searched."));
        }
        let names = distinct(entries.iter().map(String::as_str)).join(", ");
        Ok(Room { tests, names, folders: RefCell::default(), ctx: Rc::clone(ctx) })
    }

    fn is_closed(&self, path: &str) -> Result<bool, Unresolved> {
        let full = self.ctx.resolve(path);
        let real = canonical(&full)?;
        if self.tests.iter().any(|test| test.closes(&real)) {
            return Ok(true);
        }
        let patterns: Vec<&Closed> = self.tests.iter().filter(|test| matches!(test, Closed::Glob(_))).collect();
        let mut at = full;
        while !patterns.is_empty() && dirname(&at) != at {
            // A pattern closes a link by the link's own name, which resolving the whole path would lose.
            let folder = dirname(&at);
            let named = folded(&join(&[&self.resolved(&folder)?, at.get(folder.len()..).unwrap_or_default()]));
            if patterns.iter().any(|pattern| pattern.closes(&named)) {
                return Ok(true);
            }
            at = folder;
        }
        Ok(false)
    }

    fn resolved(&self, folder: &str) -> Result<String, Unresolved> {
        if let Some(known) = self.folders.borrow().get(folder) {
            return Ok(known.clone());
        }
        let real = canonical(folder)?;
        self.folders.borrow_mut().insert(folder.to_string(), real.clone());
        Ok(real)
    }

    /// True for a path that cannot be resolved as well.
    pub fn closes(&self, path: &str) -> bool {
        self.is_closed(path).unwrap_or(true)
    }

    /// The refusal when a path that was asked for is closed.
    pub fn refuse(&self, paths: &[String]) -> Option<Row> {
        paths.iter().find_map(|path| match self.is_closed(path) {
            Ok(false) => None,
            Ok(true) => Some(Row::stopped(format!("clean room: refused. That target is in closed_paths ({}); nothing was read back.", self.names))),
            Err(Unresolved(part)) => Some(Row::stopped(format!("clean room: refused. {part} cannot be resolved; nothing was read back."))),
        })
    }

    /// What every answer from the room ends with.
    pub fn note(&self) -> Row {
        Row::note(format!("clean room: closed paths left out of this answer ({}), so no hit is no proof they hold none.", self.names))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;
    use kit_base::Env;

    #[test]
    fn an_entry_closes_what_is_under_it() {
        let path = Closed::Path("d:/r/secret".into());
        assert!(path.closes("d:/r/secret/a/b") && path.closes("d:/r/secret") && !path.closes("d:/r/secrets/a"));
        let glob = Closed::Glob(glob_to_regexp("d:/r/**/*.key"));
        assert!(glob.closes("d:/r/a/b.key/c") && !glob.closes("d:/r/a/b"));
    }

    /// A link to a folder, of the kind every user may make.
    fn link(target: &str, at: &str) {
        #[cfg(windows)]
        let made = {
            let [at, target] = [at, target].map(|path| path.replace('/', "\\"));
            std::process::Command::new("cmd").args(["/c", "mklink", "/J", &at, &target]).output().is_ok_and(|done| done.status.success())
        };
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, at).is_ok();
        assert!(made, "{at} -> {target}");
    }

    /// A project whose list holds `entries`, asked from its own folder.
    struct Project(TempDir);

    impl Project {
        fn new(name: &str, entries: &str) -> Project {
            let dir = TempDir::new(name);
            dir.write("registry.json", "{}\n");
            dir.write("shop/.ai/config.yml", &format!("ids:\n  key: \"SHP\"\nclosed_paths: [{entries}]\n"));
            dir.write("shop/open/a.rs", "fn open_text() {}\n");
            dir.write("shop/closed folder/a.rs", "fn closed_text() {}\n");
            Project(dir)
        }

        fn told(&self, words: &[&str]) -> String {
            let dir = &self.0;
            let env = Env::from_pairs([("CLAUDE_KIT_REGISTRY", dir.path("registry.json").as_str()), ("CLAUDE_HOME", &dir.path("home")), ("CLAUDE_KIT_DB", &dir.path("kit.db"))]);
            let args = words.iter().chain(&["--clean-room"]).map(|word| word.to_string()).collect();
            let told = crate::entry::run(&kit_store::command::Call::new(args, dir.path("shop"), env, String::new(), 0)).expect("answered");
            told.stdout + &told.stderr
        }

        fn lines(&self, file: &str) -> String {
            self.told(&["lines", file])
        }

        fn is_read(&self, file: &str) -> bool {
            let told = self.lines(file);
            assert!(told.contains("_text()") != told.contains("clean room: refused"), "{file}: {told}");
            told.contains("_text()")
        }
    }

    #[test]
    fn a_folder_is_closed_under_each_name_a_link_gives_it() {
        let project = Project::new("closed-link", "vendor, not/there, keys/*.d");
        let at = |below: &str| project.0.path(&format!("shop/{below}"));
        project.0.write("shop/keys/plain/a.rs", "fn plain_text() {}\n");
        link(&at("closed folder"), &at("vendor"));
        link(&at("closed folder"), &at("other"));
        link(&at("open"), &at("keys/one.d"));
        for file in ["vendor/a.rs", "closed folder/a.rs", "other/a.rs", "keys/one.d/a.rs", "not/there/a.rs"] {
            assert!(!project.is_read(file), "{file}");
        }
        assert!(project.is_read("open/a.rs") && project.is_read("keys/plain/a.rs"));
        for (folder, is_open) in [("open", true), ("closed folder", false), ("other", false)] {
            project.0.write(&format!("shop/{folder}/a.json"), "{\"on\":\"a_value\"}");
            let told = project.told(&["value", &format!("{folder}/a.json"), "on"]);
            assert_eq!((told.contains("a_value"), told.contains("clean room: refused")), (is_open, !is_open), "{folder}: {told}");
        }
    }

    #[test]
    fn a_search_path_with_a_wildcard_is_closed_by_the_folder_before_it() {
        for entry in ["closed folder", "closed*"] {
            let project = Project::new("closed-wildcard", entry);
            for words in [&["init", "-q"][..], &["add", "-A"]] {
                let done = std::process::Command::new("git").args(words).current_dir(project.0.path("shop")).output().expect("git runs");
                assert!(done.status.success(), "{words:?}");
            }
            link(&project.0.path("shop/closed folder"), &project.0.path("shop/other"));
            let found = |path: &str| project.told(&["code", "_text", "--path", path]);
            for path in ["open/*.rs", "ope?/a.rs", "o*/a.rs", "*/*.rs"] {
                let told = found(path);
                assert!(told.contains("open_text") && !told.contains("closed_text"), "{entry}, {path}: {told}");
            }
            for path in ["closed folder/*.rs", "closed folder/*/a.rs", "other/?.rs", "open/*/../../closed folder/a.rs"] {
                let told = found(path);
                assert!(told.contains("clean room: refused. That target is in closed_paths") && !told.contains("_text()"), "{entry}, {path}: {told}");
            }
        }
    }

    #[test]
    fn an_entry_that_is_there_and_cannot_be_resolved_refuses_the_call() {
        for entry in ["vendor", "vendor/below", "vendor/*.rs"] {
            let project = Project::new("closed-broken", entry);
            assert!(project.is_read("open/a.rs"), "an entry that does not exist is skipped");
            link(&project.0.path("shop/gone"), &project.0.path("shop/vendor"));
            let told = project.lines("open/a.rs");
            assert!(told.contains(&format!("The entry {entry} of closed_paths cannot be resolved")) && !told.contains("open_text"), "{told}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_is_closed_under_its_short_name() {
        let project = Project::new("closed-short", "closed folder");
        if !std::path::Path::new(&project.0.path("shop/CLOSED~1/a.rs")).exists() {
            println!("this drive keeps no short names");
            return;
        }
        assert!(!project.is_read("CLOSED~1/a.rs") && !project.is_read(&project.0.path("shop/CLOSED~1/a.rs")) && !project.is_read("closed folder/a.rs"));
        let project = Project::new("closed-short-entry", "CLOSED~1");
        assert!(!project.is_read("closed folder/a.rs") && !project.is_read("CLOSED~1/a.rs") && project.is_read("open/a.rs"));
    }
}
