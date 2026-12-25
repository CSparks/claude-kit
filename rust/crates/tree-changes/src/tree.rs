//! Listings of files with their size and time, read from the folders in this process. Events of any session share a listing
//! that began after each of them did: it holds whatever the call of each had written.

use std::collections::HashMap;
use std::fs::{self, DirEntry};
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use ignore::gitignore::{gitconfig_excludes_path, Gitignore, GitignoreBuilder};
use ignore::WalkBuilder;
use kit_base::repo_fs::exclude_file;
use kit_base::shared_run::SharedRuns;
use kit_base::Env;

/// Size and time of last change.
pub type Stamp = (u64, SystemTime);
/// Repo-relative path with `/` to its stamp.
pub type Tree = HashMap<String, Stamp>;

const STORE: &str = ".ai";
/// The parts of the work store that change through its verbs only.
const STORE_PARTS: &[&str] = &[
    "tickets", "decisions", "questions", "notes", "epics", "requests", "inbox", "resolved", "reminders", "red-by-design",
    "SESSION.md", "agents.jsonl", "uat-handoffs.jsonl", "read-receipts.json", "REGRESSIONS.md", "SUPERSEDED.md",
];

/// The rules of the ignore files that apply in `dir`, those that count more last.
fn rules(dir: &Path, files: impl IntoIterator<Item = impl AsRef<Path>>) -> Gitignore {
    let mut builder = GitignoreBuilder::new(dir);
    // A file that is not there has no rules, and a line that cannot be read is no rule.
    files.into_iter().for_each(|file| drop(builder.add(file)));
    builder.build().unwrap_or_else(|_| Gitignore::empty())
}

/// One walk through a repo. A folder is opened once: its listing tells the size and time of its files, whether it has an
/// ignore file and whether it is a repo of its own.
struct Walk {
    /// The rules of the folders from the root to where the walk is.
    rules: Vec<Gitignore>,
    found: Tree,
}

impl Walk {
    fn ignores(&self, path: &Path, folder: bool) -> bool {
        let verdict = self.rules.iter().rev().map(|rules| rules.matched(path, folder)).find(|verdict| !verdict.is_none());
        verdict.is_some_and(|verdict| verdict.is_ignore())
    }

    /// Lists `dir`, whose path below the root is `rel`: "" for the root, else with a `/` at its end.
    fn folder(&mut self, dir: &Path, rel: &str) {
        let entries: Vec<DirEntry> = fs::read_dir(dir).into_iter().flatten().flatten().collect();
        let holds = |name: &str| entries.iter().any(|entry| entry.file_name() == name);
        if !rel.is_empty() && holds(".git") {
            return;
        }
        let own_rules = holds(".gitignore");
        if own_rules {
            self.rules.push(rules(dir, [dir.join(".gitignore")]));
        }
        for entry in &entries {
            let name = entry.file_name();
            if name == ".git" || (rel.is_empty() && name == STORE) {
                continue;
            }
            let (path, folder) = (entry.path(), entry.file_type().is_ok_and(|kind| kind.is_dir()));
            if self.ignores(&path, folder) {
                continue;
            }
            let below = format!("{rel}{}", name.to_string_lossy());
            if folder {
                self.folder(&path, &(below + "/"));
            } else if let Some(stamp) = entry.metadata().ok().and_then(|meta| Some((meta.len(), meta.modified().ok()?))) {
                self.found.insert(below, stamp);
            }
        }
        if own_rules {
            self.rules.pop();
        }
    }
}

fn list_files(root: &str) -> Tree {
    let outside = gitconfig_excludes_path().into_iter().chain(exclude_file(root).map(Into::into));
    let mut walk = Walk { rules: vec![rules(Path::new(root), outside)], found: Tree::new() };
    walk.folder(Path::new(root), "");
    walk.found
}

/// Every file git would not ignore, without the work store and without nested repos.
pub fn files(root: &str, env: &Env) -> Arc<Tree> {
    static RUNS: SharedRuns<Arc<Tree>> = SharedRuns::new();
    RUNS.for_event(root, env, || Arc::new(list_files(root)))
}

/// The guarded files of the work store, which may lie in another repo behind a link.
pub fn store_files(root: &str, env: &Env) -> Arc<Tree> {
    static RUNS: SharedRuns<Arc<Tree>> = SharedRuns::new();
    RUNS.for_event(root, env, || Arc::new(list_store(root)))
}

fn collect(builder: &WalkBuilder, root: &Path, into: &mut Tree) {
    for entry in builder.build().flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        let (Ok(rel), Ok(changed)) = (entry.path().strip_prefix(root), meta.modified()) else { continue };
        if !meta.is_dir() {
            into.insert(rel.to_string_lossy().replace('\\', "/"), (meta.len(), changed));
        }
    }
}

fn list_store(root: &str) -> Tree {
    let root = Path::new(root);
    let mut found = Tree::new();
    for part in STORE_PARTS {
        let path = root.join(STORE).join(part);
        if path.exists() {
            collect(WalkBuilder::new(path).standard_filters(false), root, &mut found);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Repo;
    use kit_base::exec::git_try;

    #[test]
    fn the_listing_is_gits_without_the_store_and_the_nested_repos() {
        let repo = Repo::bare();
        for (file, text) in [
            (".gitignore", "*.log\n/out\nbuild/\n!keep.log\nsub/*.tmp\n"),
            (".git/info/exclude", "private.txt\n"),
            (".ai/config.yml", ""),
            ("a.rs", "a"),
            ("a.log", ""),
            ("keep.log", ""),
            ("private.txt", ""),
            ("out/a.rs", ""),
            ("src/out/a.rs", ""),
            ("src/.hidden/a.rs", ""),
            ("src/build/a.rs", ""),
            ("src/.gitignore", "!a.log\n*.gen\n/only-here\n"),
            ("src/a.log", ""),
            ("src/b.log", ""),
            ("src/deep/a.gen", ""),
            ("src/deep/only-here", ""),
            ("src/only-here", ""),
            ("src/deep/.gitignore", "!a.gen\n"),
            ("sub/a.tmp", ""),
            ("sub/deep/a.tmp", ""),
            ("sub/.ai/a.md", ""),
            ("nested/a.rs", ""),
        ] {
            repo.write(file, text);
        }
        assert!(git_try(&["init", "-q", "nested"], &repo.dir.path("repo"), &repo.env).ok);
        let gits = git_try(&["ls-files", "-z", "--others", "--exclude-standard"], &repo.dir.path("repo"), &repo.env);
        let mut gits: Vec<&str> = gits.out.split('\0').filter(|rel| !rel.is_empty() && !rel.starts_with(".ai/") && *rel != "nested/").collect();
        gits.sort();
        let found = files(&repo.root(), &repo.env);
        let mut ours: Vec<&str> = found.keys().map(String::as_str).collect();
        ours.sort();
        assert_eq!(ours, gits);
        assert!(ours.contains(&"src/deep/a.gen") && ours.contains(&"src/deep/only-here"), "{ours:?}");
        assert_eq!(found["a.rs"].0, 1);
    }

    #[test]
    fn events_that_came_before_a_listing_share_it_and_a_later_one_sees_what_was_written() {
        let repo = Repo::bare();
        repo.write("a.rs", "a");
        let (one, two) = (repo.env.for_event(), repo.env.for_event());
        let root = repo.root();
        let first = files(&root, &one);
        assert!(Arc::ptr_eq(&first, &files(&root, &two)));
        repo.write("b.rs", "b");
        let later = files(&root, &repo.env.for_event());
        assert!(later.contains_key("b.rs") && !first.contains_key("b.rs"));
    }
}
