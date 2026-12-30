//! Which published copies go, and how. It runs before `current` moves, so the copy it is to lead to stays as well as the one it
//! leads to. A copy also stays when `current` left it last, when it is one of the newest or young (a session that started
//! inside calls its scripts by path), and when something runs from it.

use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use kit_base::guarded_delete::{is_plain_folder, remove_folder_beneath};
use kit_base::published_link::current_sha;
use kit_base::Env;
use regex::Regex;

use crate::holders;
use crate::places::{copies, join, previous, Copy};

pub struct Pruning<'a> {
    pub runtime: &'a str,
    /// The copy `current` is to lead to.
    pub next: &'a str,
    /// How many of the newest copies stay whatever else holds. With 1 the copy `current` left may go too.
    pub keep: usize,
    /// How long a copy stays after its folder last changed.
    pub grace_ms: i64,
    pub now_ms: i64,
    pub env: &'a Env,
    /// What names the copies in use, [`holders::running`].
    pub running: &'a dyn Fn() -> Option<Vec<String>>,
}

/// The folder a copy is renamed to before it is deleted.
fn is_leaving(name: &str) -> bool {
    static LEAVING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\.leaving-[0-9a-f]{7,40}-[0-9]+$").unwrap_or_else(|error| unreachable!("fixed pattern: {error}")));
    LEAVING.is_match(name)
}

impl Pruning<'_> {
    /// Deletes what may go; one line for each copy that should have gone and did not.
    pub fn prune(&self) -> Vec<String> {
        let mut notes: Vec<String> = self.left_over().iter().filter_map(|name| self.delete(name).err()).collect();
        let all = copies(self.runtime);
        let brokers = match holders::of_brokers(&all, self.env) {
            Ok(brokers) => brokers,
            Err(why) => {
                notes.push(format!("no old copy is deleted: {why}"));
                return notes;
            }
        };
        let back = if self.keep > 1 { previous(self.runtime) } else { String::new() };
        let is_old = |copy: &&Copy| copy.changed_ms <= self.now_ms - self.grace_ms && copy.sha != back && copy.sha != self.next && !brokers.contains(&copy.sha);
        for copy in all.iter().skip(self.keep).filter(is_old) {
            // Asked anew for each: a program may start from a copy at any time.
            let Some(lines) = (self.running)() else {
                notes.push("no old copy is deleted: the running processes cannot be listed".to_string());
                break;
            };
            let held = copy.sha == current_sha(self.runtime) || holders::has_mark(&join(&[self.runtime, &copy.sha])) || holders::names(&lines, self.runtime, &copy.sha);
            if !held {
                notes.extend(self.remove(&copy.sha).err());
            }
        }
        notes
    }

    /// Copies an earlier publish did not get to delete to the end.
    fn left_over(&self) -> Vec<String> {
        let names = fs::read_dir(self.runtime).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().into_string().ok());
        names.filter(|name| is_leaving(name)).collect()
    }

    /// The copy loses its name first, which fails while a file of it is open: then it stays whole.
    fn remove(&self, sha: &str) -> Result<(), String> {
        let copy = join(&[self.runtime, sha]);
        let leaving = format!(".leaving-{sha}-{}", std::process::id());
        if !is_plain_folder(Path::new(&copy)) {
            return Err(format!("{copy} is kept: it is no plain folder"));
        }
        fs::rename(&copy, join(&[self.runtime, &leaving])).map_err(|why| format!("{copy} is kept: a file of it is in use ({why})"))?;
        self.delete(&leaving)
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        let folder = join(&[self.runtime, name]);
        remove_folder_beneath(Path::new(self.runtime), Path::new(&folder)).map_err(|why| format!("{folder} is left for the next publish: {why}"))
    }
}
