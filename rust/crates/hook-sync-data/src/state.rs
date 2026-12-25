//! What the hook and the worker share, in the private state folder: the lock of a data repo, the store's signature at
//! the last sync and the words waiting for the next Stop.

use std::fs::{self, OpenOptions};
use std::io::Write;

use kit_base::private_dir::{private_dir, read_private, write_replacing};
use kit_base::Env;
use kit_broker::lock::pid_alive;
use serde_json::Value;

const FOLDER: &str = "sync-data";

pub struct State {
    dir: String,
    project: String,
    repo: String,
}

fn key(path: &str) -> String {
    let plain: String = path.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    plain.trim_matches('-').to_string()
}

impl State {
    pub fn new(project: &str, data_root: &str, env: &Env) -> State {
        State { dir: private_dir(FOLDER, env), project: key(project), repo: key(data_root) }
    }

    fn file(&self, name: &str) -> String {
        format!("{}/{name}", self.dir)
    }

    /// True while a worker runs for the repo.
    pub fn held(&self) -> bool {
        read_private(&self.file(&format!("{}.lock", self.repo))).trim().parse::<i64>().is_ok_and(pid_alive)
    }

    /// Takes the repo's one run for this process, which is the worker: a lock it leaves behind names a dead process
    /// and is replaced.
    pub fn lock(&self) -> bool {
        if self.held() {
            return false;
        }
        let path = self.file(&format!("{}.lock", self.repo));
        let _ = fs::remove_file(&path);
        let made = OpenOptions::new().write(true).create_new(true).open(&path);
        made.and_then(|mut file| write!(file, "{}", std::process::id())).is_ok()
    }

    pub fn unlock(&self) {
        let _ = fs::remove_file(self.file(&format!("{}.lock", self.repo)));
    }

    /// The signature the run being started covers.
    pub fn starting(&self, signature: &str) {
        write_replacing(&self.dir, &format!("{}.starting", self.project), signature);
    }

    /// The signature a run is to cover, read when it begins.
    pub fn wanted(&self) -> String {
        read_private(&self.file(&format!("{}.starting", self.project)))
    }

    pub fn synced(&self, signature: &str) {
        write_replacing(&self.dir, &format!("{}.synced", self.project), signature);
    }

    /// True when the last run that ended well covered this signature.
    pub fn covers(&self, signature: &str) -> bool {
        read_private(&self.file(&format!("{}.synced", self.project))) == signature
    }

    pub fn leave(&self, said: &Value) {
        write_replacing(&self.dir, &format!("{}.said", self.project), &said.to_string());
    }

    /// The words a run left, once.
    pub fn take(&self) -> Option<Value> {
        let path = self.file(&format!("{}.said", self.project));
        let text = read_private(&path);
        if text.is_empty() {
            return None;
        }
        let _ = fs::remove_file(path);
        serde_json::from_str(&text).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    #[test]
    fn a_lock_a_dead_worker_left_is_replaced() {
        let temp = TempDir::new("sync-lock");
        let mut env = Env::default();
        for name in ["HOME", "USERPROFILE", "TMPDIR", "TEMP", "TMP", "LOCALAPPDATA"] {
            env.set(name, &temp.path(""));
        }
        let state = State::new("project", "data", &env);
        std::fs::write(state.file("data.lock"), "999999999").expect("lock");
        assert!(!state.held() && state.lock());
        assert!(state.held() && !state.lock());
    }
}
