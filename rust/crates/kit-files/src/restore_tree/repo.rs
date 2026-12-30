//! What `restore-tree` asks git and has it do. Every path is seen from the top of the checkout, with forward slashes.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use kit_base::exec::git_try_within;
use kit_base::jspath::{self, slashed, Style};
use kit_base::{local_files, paths, Env};
use kit_store::command::Call;
use kit_store::history_blobs::{blob_id, endings, recorded_blobs};

use crate::on_disk::{holds_a_file, is_inside, is_link, link_on_the_way, relative, remove, remove_if_empty};
use super::plan::Found;

/// Files of one git call, which has to fit a command line.
const CHUNK: usize = 100;
/// The longest one git call may take: a checkout of a large folder on a busy disk, or the log of a long history.
const GIT_LIMIT_MS: u64 = 30 * 60 * 1000;
const FILE_MAX_BYTES: u64 = 256 * 1024 * 1024;
const REGULAR_FILES: [&str; 2] = ["100644", "100755"];
const SUBMODULE: &str = "160000";
/// The bytes as they are and with LF endings: the two forms a blob of the file can have.
const STORED_FORMS: usize = 2;

/// The ids each file's bytes could have in git when it was judged.
pub type Judged = BTreeMap<String, Vec<String>>;

pub struct Repo<'a> {
    /// The real path of the checkout's top.
    pub root: String,
    env: &'a Env,
}

fn listed(out: &str) -> impl Iterator<Item = &str> {
    out.split('\0').filter(|part| !part.is_empty())
}

impl<'a> Repo<'a> {
    pub fn of(cwd: &str, env: &'a Env) -> Result<Repo<'a>, String> {
        let root = jspath::realpath(&paths::git_root(cwd, env)).ok_or_else(|| format!("{cwd} is not inside a git repository"))?;
        Ok(Repo { root, env })
    }

    fn git(&self, args: &[&str], paths: &[&str]) -> Result<String, String> {
        let args = [&["--literal-pathspecs", "-c", "core.quotepath=false"], args, &["--"], paths].concat();
        let done = git_try_within(&args, &self.root, self.env, GIT_LIMIT_MS);
        if done.ok { Ok(done.out) } else { Err(kit_base::jstext::trim(&done.out).to_string()) }
    }

    fn at(&self, path: &str) -> String {
        jspath::join(Style::native(), &[&self.root, path])
    }

    /// The folders the command line names; none may be the top, lie outside or in `.git`, or behind a link.
    pub fn folders(&self, call: &Call, named: &[String]) -> Result<Vec<String>, String> {
        let from = jspath::realpath(&call.cwd).unwrap_or_else(|| call.cwd.clone());
        let folder = |name: &String| {
            let full = jspath::resolve(Style::native(), &from, &[name]);
            let rel = slashed(&relative(&self.root, &full));
            if jspath::is_absolute(Style::native(), &rel) || rel == ".." || rel.starts_with("../") {
                return Err(format!("{name} is outside the repository {}", self.root));
            }
            if rel.is_empty() {
                return Err("the repository root cannot be restored whole: name the directories".to_string());
            }
            if rel == ".git" || rel.starts_with(".git/") {
                return Err(format!("{name} is inside .git"));
            }
            match link_on_the_way(&full, &self.root) {
                Some(link) => Err(format!("{link} is a link: name the real directory")),
                None => Ok(rel),
            }
        };
        named.iter().map(folder).collect()
    }

    /// Refuses files whose folder is, or lies behind, a link: a change there would land wherever the link leads.
    pub fn check_folders<'p>(&self, files: impl Iterator<Item = &'p str>) -> Result<(), String> {
        let above: BTreeSet<&str> = files.filter_map(|file| Some(file.rsplit_once('/')?.0)).collect();
        above.into_iter().try_for_each(|folder| self.check_folder(folder))
    }

    fn check_folder(&self, folder: &str) -> Result<(), String> {
        let full = self.at(folder);
        if !is_inside(&self.root, &full) {
            return Err(format!("{folder} is outside the repository {}", self.root));
        }
        link_on_the_way(&full, &self.root).map_or(Ok(()), |link| Err(format!("{link} is a link: nothing is changed behind it")))
    }

    pub fn commit(&self, rev: &str) -> Result<String, String> {
        if rev.starts_with('-') {
            return Err(format!("{rev} is not a revision"));
        }
        let commit = git_try_within(&["rev-parse", "--verify", "--quiet", &format!("{rev}^{{commit}}")], &self.root, self.env, GIT_LIMIT_MS);
        let id = kit_base::jstext::trim(&commit.out);
        if commit.ok && !id.is_empty() { Ok(id.to_string()) } else { Err(format!("{rev} names no commit")) }
    }

    /// The blob of each regular file the commit holds in the folders.
    pub fn blobs(&self, commit: &str, folders: &[String]) -> Result<BTreeMap<String, String>, String> {
        let out = self.git(&["ls-tree", "-r", "-z", commit], &words(folders))?;
        let blob = |entry: &str| {
            let (meta, path) = entry.split_once('\t')?;
            let mut meta = meta.split(' ');
            let (mode, kind, id) = (meta.next()?, meta.next()?, meta.next()?);
            (kind == "blob" && REGULAR_FILES.contains(&mode)).then(|| (path.to_string(), id.to_string()))
        };
        Ok(listed(&out).filter_map(blob).collect())
    }

    /// The files on disk in the folders, but for ignored ones, and how each stands to the revision's `target` and to history.
    pub fn found(&self, folders: &[String], target: &BTreeMap<String, String>) -> Result<(BTreeMap<String, Found>, Judged), String> {
        let folders_named = words(folders);
        let tracked = self.git(&["ls-files", "-z", "--cached"], &folders_named)?;
        let tracked: BTreeSet<&str> = listed(&tracked).collect();
        let others = self.git(&["ls-files", "-z", "--others", "--exclude-standard"], &folders_named)?;
        let head = self.blobs("HEAD", folders)?;
        self.check_folders(tracked.iter().copied().chain(listed(&others)).chain(target.keys().map(String::as_str)))?;

        let mut found = BTreeMap::new();
        let mut judged = Judged::new();
        let mut unproven: Vec<&str> = Vec::new();
        for path in tracked.iter().copied().chain(listed(&others)).filter(|path| holds_a_file(&self.at(path))) {
            let forms = self.stored_forms(path);
            let is = |blobs: &BTreeMap<String, String>| blobs.get(path).is_some_and(|id| forms.contains(id));
            let stands = Found { is_tracked: tracked.contains(path), is_target: is(target), is_recoverable: is(&head) };
            found.insert(path.to_string(), stands);
            if !stands.is_target && !stands.is_recoverable {
                unproven.push(path);
            }
            judged.insert(path.to_string(), forms);
        }
        let recorded = self.recorded(&unproven);
        for path in unproven {
            let is_recorded = recorded.get(path).is_some_and(|ids| judged[path].iter().any(|form| ids.contains(form)));
            found.entry(path.to_string()).and_modify(|stands| stands.is_recoverable = is_recorded);
        }
        Ok((found, judged))
    }

    /// Refuses a file that holds other bytes than the ones it was judged by. Reading the history takes long enough for
    /// another writer to save it, so it is asked right before the file changes. One that is gone loses nothing.
    fn check_unchanged(&self, file: &str, judged: &Judged) -> Result<(), String> {
        let is_same = !holds_a_file(&self.at(file)) || judged.get(file).is_some_and(|forms| !forms.is_empty() && *forms == self.stored_forms(file));
        if is_same { Ok(()) } else { Err(format!("{file} was saved by another writer meanwhile: stopped before it and the rest, run it again")) }
    }

    /// The ids the bytes on disk can have in git; none for a file too large to judge or one that cannot be read.
    fn stored_forms(&self, path: &str) -> Vec<String> {
        let path = self.at(path);
        // A link in the file's place holds the other file's bytes, not its own.
        let is_judged = !is_link(&path) && local_files::metadata(&path).is_ok_and(|found| found.len() <= FILE_MAX_BYTES);
        let bytes = if is_judged { local_files::read(&path).ok() } else { None };
        bytes.map(|bytes| endings(bytes).iter().take(STORED_FORMS).map(|form| blob_id(form)).collect()).unwrap_or_default()
    }

    fn recorded(&self, paths: &[&str]) -> HashMap<String, HashSet<String>> {
        recorded_blobs(&self.root, paths, self.env, GIT_LIMIT_MS)
    }

    /// Of `paths`, those whose index entry no reachable commit holds: staged work that setting the index to HEAD would lose.
    pub fn staged_only(&self, paths: &[String], folders: &[String]) -> Result<Vec<String>, String> {
        let (head, asked) = (self.blobs("HEAD", folders)?, paths.iter().map(String::as_str).collect::<HashSet<_>>());
        let out = self.git(&["ls-files", "-s", "-z"], &words(folders))?;
        let entry = |entry: &'_ str| {
            let (meta, path) = entry.split_once('\t')?;
            let mut meta = meta.split(' ');
            let (mode, id, stage) = (meta.next()?, meta.next()?, meta.next()?);
            let differs = mode != SUBMODULE && stage == "0" && head.get(path).is_none_or(|at_head| at_head != id);
            (differs && asked.contains(path)).then(|| (path.to_string(), id.to_string()))
        };
        let staged: Vec<(String, String)> = listed(&out).filter_map(entry).collect();
        let recorded = self.recorded(&staged.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>());
        let is_held = |path: &String, id: &String| recorded.get(path).is_some_and(|ids| ids.contains(id));
        Ok(staged.into_iter().filter(|(path, id)| !is_held(path, id)).map(|(path, _)| path).collect())
    }

    fn restore(&self, args: &[&str], files: &[&str]) -> Result<(), String> {
        files.chunks(CHUNK).try_for_each(|files| self.git(&[&["restore"], args].concat(), files).map(drop))
    }

    /// Sets the index entries of files HEAD lacks to HEAD's, which drops them.
    pub fn unstage(&self, files: &[&str]) -> Result<(), String> {
        self.restore(&["--source=HEAD", "--staged"], files)
    }

    /// Git writes the commit's version of the files. With `is_head` their index entries are set too: git may write a file
    /// with other line ends than the entry was made from, and would then list it as changed.
    pub fn check_out(&self, commit: &str, files: &[String], is_head: bool, judged: &Judged) -> Result<(), String> {
        let source = format!("--source={commit}");
        let args: &[&str] = if is_head { &[&source, "--worktree", "--staged"] } else { &[&source, "--worktree"] };
        files.chunks(CHUNK).try_for_each(|files| {
            self.check_folders(files.iter().map(String::as_str))?;
            files.iter().try_for_each(|file| self.check_unchanged(file, judged))?;
            self.restore(args, &words(files))
        })
    }

    /// Each folder is judged again right before its file goes: a link may have taken its place since the plan was made.
    pub fn remove(&self, files: &[String], emptied: &[String], judged: &Judged) -> Result<(), String> {
        for file in files {
            self.check_folders(std::iter::once(file.as_str()))?;
            self.check_unchanged(file, judged)?;
            remove(&self.at(file)).map_err(|why| format!("{file}: {why}"))?;
        }
        for folder in emptied {
            self.check_folder(folder)?;
            remove_if_empty(&self.at(folder));
        }
        Ok(())
    }
}

fn words(list: &[String]) -> Vec<&str> {
    list.iter().map(String::as_str).collect()
}

#[cfg(test)]
mod tests {
    use hook_core::testing::TempDir;

    use super::*;

    const WHO: [&str; 6] = ["-c", "user.name=a", "-c", "user.email=a@b", "-c", "core.autocrlf=false"];

    #[test]
    fn a_file_saved_after_it_was_judged_is_neither_removed_nor_overwritten() {
        let (dir, env) = (TempDir::new("restore-judged"), Env::from_process());
        let root = dir.path("");
        let git = |args: &[&str]| assert!(git_try_within(&[&WHO, args].concat(), &root, &env, GIT_LIMIT_MS).ok, "git {args:?}");
        git(&["init", "-q"]);
        for file in ["a/kept.rs", "a/saved.rs"] {
            dir.write(file, "old\n");
        }
        git(&["add", "."]);
        git(&["commit", "-qm", "one"]);

        let repo = Repo::of(&root, &env).unwrap();
        let folders = ["a".to_string()];
        let (_, judged) = repo.found(&folders, &repo.blobs("HEAD", &folders).unwrap()).unwrap();
        dir.write("a/saved.rs", "another writer's\n");
        dir.write("a/new.rs", "another writer's\n");
        let both = ["a/kept.rs", "a/saved.rs"].map(String::from);

        let written = repo.check_out("HEAD", &both, false, &judged);
        assert!(written.is_err_and(|why| why.contains("a/saved.rs was saved by another writer")));
        assert!(repo.check_out("HEAD", &["a/new.rs".to_string()], false, &judged).is_err(), "a file that was not there");
        assert!(repo.remove(&both, &[], &judged).is_err());
        assert_eq!(std::fs::read_to_string(dir.path("a/saved.rs")).unwrap(), "another writer's\n");
        assert!(!std::path::Path::new(&dir.path("a/kept.rs")).exists(), "the unchanged one goes");
    }
}
