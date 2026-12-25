//! The last look before a replayed history becomes the branch and is pushed. It knows nothing of how the replay was made:
//! it lists the files of the four commits and asks whether anybody's work is missing from the result.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::git::{failed, Failure, Repo};

const FILES_NAMED: usize = 10;

pub struct Histories<'a> {
    /// The last commit both sides have.
    pub base: &'a str,
    pub local: &'a str,
    pub remote: &'a str,
    pub result: &'a str,
}

/// Each path with its mode, type and object name.
type Files = BTreeMap<String, String>;

fn files(repo: &Repo, commit: &str) -> Result<Files, Failure> {
    let listed = repo.need(&["ls-tree", "-r", "-z", "--full-tree", commit])?;
    let found: Option<Files> = listed.split('\0').filter(|row| !row.is_empty()).map(|row| row.split_once('\t').map(|(entry, path)| (path.to_string(), entry.to_string()))).collect();
    // A store is never empty, so an empty list is a listing that failed.
    found.filter(|files| !files.is_empty()).ok_or_else(|| failed("git", format!("git ls-tree listed no file of {commit}")))
}

/// The contents of blobs, in one run.
fn blobs<'e>(repo: &Repo, entries: impl Iterator<Item = &'e String>) -> Result<HashMap<String, Vec<u8>>, Failure> {
    let unread = || failed("git", "git cat-file gave a file in another form");
    let entries: BTreeSet<&String> = entries.collect();
    let mut held = HashMap::new();
    if entries.is_empty() {
        return Ok(held);
    }
    let asked: String = entries.iter().map(|entry| format!("{}\n", oid(entry))).collect();
    let out = repo.need_with(&["cat-file", "--batch"], repo.env, Some(asked.as_bytes()))?.out;
    // `<oid> blob <size>\n<content>\n` for each.
    let mut rest = out.as_slice();
    for entry in entries {
        let end = rest.iter().position(|&b| b == b'\n').ok_or_else(unread)?;
        let head = String::from_utf8_lossy(&rest[..end]).into_owned();
        let size = head.strip_prefix(&format!("{} blob ", oid(entry))).and_then(|size| size.parse::<usize>().ok()).ok_or_else(unread)?;
        let content = rest.get(end + 1..end + 1 + size).ok_or_else(unread)?;
        held.insert(entry.clone(), content.to_vec());
        rest = rest.get(end + size + 2..).ok_or_else(unread)?;
    }
    Ok(held)
}

fn oid(entry: &str) -> &str {
    entry.rsplit(' ').next().unwrap_or("")
}

fn lines(content: &[u8]) -> HashSet<&[u8]> {
    content.split(|&b| b == b'\n').filter(|line| !line.is_empty()).collect()
}

/// The paths whose change on one side is not in the result. A change of a file the other side left alone must be there to the
/// byte. Where both changed it, or the file is new and may be a moved one that the other side edited, every line this side
/// added must be there: in that file, or in one the other side added, where a moved file's edit goes.
fn lost_changes(repo: &Repo, base: &Files, side: &Files, other: &Files, result: &Files) -> Result<Vec<String>, Failure> {
    let mut lost = Vec::new();
    let mut to_read: Vec<&String> = Vec::new();
    for path in base.keys().chain(side.keys().filter(|path| !base.contains_key(*path))) {
        let (before, now, kept) = (base.get(path), side.get(path), result.get(path));
        if now == before || now == kept {
            continue;
        }
        let alone = other.get(path) == before;
        match now {
            Some(_) if before.is_none() || !alone => to_read.push(path),
            None if !alone => {}
            _ => lost.push(path.clone()),
        }
    }
    if to_read.is_empty() {
        return Ok(lost);
    }
    let gone: Vec<&String> = base.iter().filter(|(path, _)| !side.contains_key(*path)).map(|(_, entry)| entry).collect();
    let added: Vec<&String> = result.iter().filter(|(path, _)| !base.contains_key(*path) && other.contains_key(*path)).map(|(_, entry)| entry).collect();
    let of_paths = to_read.iter().flat_map(|path| [base, side, result].into_iter().filter_map(|files| files.get(*path)));
    let held = blobs(repo, of_paths.chain(gone.iter().copied()).chain(added.iter().copied()))?;
    let read = |entry: &String| held.get(entry).map(|content| lines(content)).unwrap_or_default();
    for path in to_read {
        let before: HashSet<&[u8]> = match base.get(path) {
            Some(entry) => read(entry),
            None => gone.iter().flat_map(|entry| read(entry)).collect(),
        };
        let mine: Vec<&[u8]> = side.get(path).map(read).unwrap_or_default().into_iter().filter(|line| !before.contains(line)).collect();
        let holds = |entry: &String| {
            let there = read(entry);
            mine.iter().all(|line| there.contains(line))
        };
        let found = match result.get(path) {
            Some(entry) => holds(entry),
            None => added.iter().any(|entry| holds(entry)),
        };
        if !found {
            lost.push(path.clone());
        }
    }
    Ok(lost)
}

/// Refuses a result that lacks a file of either side which nobody deleted, or a change of either side.
pub fn check(repo: &Repo, histories: &Histories) -> Result<(), Failure> {
    let [base, local, remote, result] = [histories.base, histories.local, histories.remote, histories.result].map(|commit| files(repo, commit));
    let (base, local, remote, result) = (base?, local?, remote?, result?);
    let deleted = |path: &String| base.contains_key(path) && !(local.contains_key(path) && remote.contains_key(path));
    let mut lost: BTreeSet<String> = local.keys().chain(remote.keys()).filter(|path| !result.contains_key(*path) && !deleted(path)).cloned().collect();
    lost.extend(lost_changes(repo, &base, &local, &remote, &result)?);
    lost.extend(lost_changes(repo, &base, &remote, &local, &result)?);
    if lost.is_empty() {
        return Ok(());
    }
    let error = format!("taking in the remote's commits would lose work in {} file(s), so nothing was moved or pushed", lost.len());
    Err(Failure { kind: "lost", files: lost.into_iter().take(FILES_NAMED).collect(), error })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step_tests::{commit, git, machine_env};
    use hook_core::testing::TempDir;

    /// A repo whose `local` and `remote` branches part after `base`, and what the check says of a result.
    struct Fixture {
        temp: TempDir,
        env: kit_base::Env,
    }

    const LOG: &str = "{\"n\":0}\n";

    impl Fixture {
        fn new(label: &str) -> Fixture {
            let temp = TempDir::new(label);
            let made = Fixture { env: machine_env(&temp.path("")), temp };
            let files = [("kept.md", "k\n"), ("moved.md", "one\ntwo\nthree\n"), ("log.jsonl", LOG), ("old.md", "o\n")];
            made.git(&["init", "-q", "-b", "base"]);
            made.git(&["config", "core.autocrlf", "false"]);
            commit(&made.root(), &made.env, &files, "base");
            made
        }

        fn root(&self) -> String {
            self.temp.path("")
        }

        fn git(&self, args: &[&str]) -> String {
            git(&self.root(), &self.env, args)
        }

        /// A commit on `from` under the name `to`, with these files written and those removed.
        fn make(&self, from: &str, to: &str, files: &[(&str, &str)], removed: &[&str]) {
            self.git(&["checkout", "-q", "-b", to, from]);
            for name in removed {
                self.git(&["rm", "-q", name]);
            }
            commit(&self.root(), &self.env, files, to);
        }

        fn lost(&self, result: &str) -> Vec<String> {
            let root = self.root();
            let histories = Histories { base: "base", local: "local", remote: "remote", result };
            match check(&Repo { root: &root, env: &self.env }, &histories) {
                Ok(()) => Vec::new(),
                Err(failure) if failure.kind == "lost" => failure.files,
                Err(failure) => panic!("{failure:?}"),
            }
        }
    }

    #[test]
    fn a_result_that_lacks_work_of_either_side_is_refused() {
        let at = Fixture::new("kept-lost");
        at.make("base", "local", &[("kept.md", "k2\n"), ("mine.md", "m\n"), ("log.jsonl", "{\"n\":0}\n{\"n\":1}\n")], &["old.md"]);
        at.make("base", "remote", &[("theirs.md", "t\n"), ("log.jsonl", "{\"n\":0}\n{\"n\":2}\n")], &[]);
        assert_eq!(at.lost("remote"), ["kept.md", "log.jsonl", "mine.md", "old.md"], "every local commit dropped");
        assert_eq!(at.lost("local"), ["log.jsonl", "theirs.md"], "the remote's commit dropped");
        at.git(&["checkout", "-q", "--orphan", "bare"]);
        at.git(&["rm", "-rfq", "--cached", "."]);
        at.git(&["add", "log.jsonl"]);
        at.git(&["commit", "-q", "-m", "one file"]);
        assert_eq!(at.lost("bare").len(), 5, "only the conflicted file is left");
        at.git(&["checkout", "-qf", "remote"]);
        at.make("remote", "whole", &[("kept.md", "k2\n"), ("mine.md", "m\n"), ("log.jsonl", "{\"n\":0}\n{\"n\":2}\n{\"n\":1}\n")], &["old.md"]);
        assert!(at.lost("whole").is_empty());
    }

    #[test]
    fn an_edit_of_a_file_the_other_side_moved_is_found_where_it_went() {
        let at = Fixture::new("kept-moved");
        at.make("base", "local", &[("moved.md", "one\ntwo\nthree\nfour\n")], &[]);
        at.make("base", "remote", &[("archive/moved.md", "one\n2\nthree\n")], &["moved.md"]);
        assert_eq!(at.lost("remote"), ["moved.md"]);
        at.make("remote", "merged", &[("archive/moved.md", "one\n2\nthree\nfour\n")], &[]);
        assert!(at.lost("merged").is_empty());
    }
}
