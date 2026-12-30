//! Refs and linked work trees read from a repo's files, so a hook that asks about a name starts no git.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use kit_base::jspath::{self, Style};
use kit_base::{jstext, local_files, Env};

/// The git folders of the work tree `root`.
pub struct GitDirs {
    /// `.git`, or the folder a `.git` file points at.
    pub own: String,
    /// Where refs and objects are: another folder only in a linked work tree.
    pub common: String,
}

fn read(path: &str) -> String {
    local_files::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn hash_files(folder: &str, into: &mut DefaultHasher) {
    let mut entries: Vec<_> = local_files::entries(folder).into_iter().flatten().filter_map(|entry| entry.path().to_str().map(str::to_string)).collect();
    entries.sort();
    for path in entries {
        path.hash(into);
        if local_files::is_dir(&path) {
            hash_files(&path, into);
        } else {
            local_files::read(&path).unwrap_or_default().hash(into);
        }
    }
}

/// None for a folder that is no work tree, and for one whose `.git` file points off the local drives.
pub fn git_dirs(root: &str) -> Option<GitDirs> {
    let marker = join(&[root, ".git"]);
    let own = if local_files::metadata(&marker).ok()?.is_dir() {
        marker
    } else {
        let target = read(&marker).lines().find_map(|line| line.strip_prefix("gitdir:").map(|t| jstext::trim(t).to_string()))?;
        jspath::resolve(Style::native(), root, &[&target])
    };
    let shared = jstext::trim(&read(&join(&[&own, "commondir"]))).to_string();
    let common = if shared.is_empty() { own.clone() } else { jspath::resolve(Style::native(), &own, &[&shared]) };
    (local_files::stays_local(&own) && local_files::stays_local(&common)).then_some(GitDirs { own, common })
}

impl GitDirs {
    pub fn is_linked_worktree(&self) -> bool {
        self.own != self.common
    }

    fn packed(&self) -> String {
        read(&join(&[&self.common, "packed-refs"]))
    }

    /// `name` is a whole ref name: `refs/heads/x`.
    pub fn has_ref(&self, name: &str) -> bool {
        if name.split('/').any(|part| part.is_empty() || part == "..") {
            return false;
        }
        local_files::is_file(&join(&[&self.common, name])) || self.packed().lines().any(|line| line.split_once(' ').is_some_and(|(_, found)| found == name))
    }

    /// The ref a symbolic ref such as `refs/remotes/origin/HEAD` points at, "" when there is none.
    pub fn symbolic(&self, name: &str) -> String {
        jstext::trim(&read(&join(&[&self.common, name]))).strip_prefix("ref: ").unwrap_or("").to_string()
    }

    /// Some remote has a branch of this name.
    pub fn remote_has(&self, branch: &str) -> bool {
        let remotes = join(&[&self.common, "refs", "remotes"]);
        let loose = local_files::entries(&remotes)
            .map(|mut entries| entries.any(|e| self.has_ref(&format!("refs/remotes/{}/{branch}", e.file_name().to_string_lossy()))))
            .unwrap_or(false);
        loose
            || self.packed().lines().any(|line| {
                let name = line.split_once(' ').map_or("", |(_, name)| name);
                name.strip_prefix("refs/remotes/").and_then(|rest| rest.split_once('/')).is_some_and(|(_, found)| found == branch)
            })
    }

    /// The remote URLs the repo's config names.
    pub fn remote_urls(&self) -> Vec<String> {
        read(&join(&[&self.common, "config"]))
            .lines()
            .filter_map(|line| {
                let (key, value) = line.split_once('=')?;
                matches!(jstext::trim(key), "url" | "pushurl").then(|| jstext::trim(value).trim_matches('"').to_string())
            })
            .collect()
    }

    /// The repo's own config has a remote. One in another config file does not show here.
    pub fn names_a_remote(&self) -> bool {
        read(&join(&[&self.common, "config"])).contains("[remote ")
    }

    /// The same number while HEAD, the branches, the remote refs and the config stay as they are.
    pub fn state(&self) -> u64 {
        let mut all = DefaultHasher::new();
        read(&join(&[&self.own, "HEAD"])).hash(&mut all);
        for folder in ["refs/heads", "refs/remotes"] {
            hash_files(&join(&[&self.common, folder]), &mut all);
        }
        for file in ["packed-refs", "config"] {
            read(&join(&[&self.common, file])).hash(&mut all);
        }
        all.finish()
    }

    /// True where the refs are not files (`reftable`), so only git can answer.
    pub fn refs_need_git(&self) -> bool {
        local_files::is_dir(&join(&[&self.common, "reftable"]))
    }
}

/// The work tree a command pointed elsewhere by `GIT_DIR` and friends names is not the folder's.
pub fn files_answer(env: &Env) -> bool {
    ["GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR"].iter().all(|name| env.non_empty(name).is_none())
}
