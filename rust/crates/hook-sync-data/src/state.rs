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

    /// True when the caller now holds the repo's one run. A holder that is gone is replaced.
    pub fn lock(&self) -> bool {
        let path = self.file(&format!("{}.lock", self.repo));
        let holder = read_private(&path).trim().parse::<i64>().ok();
        if holder.is_some_and(pid_alive) {
            return false;
        }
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

    pub fn synced(&self) {
        let _ = fs::rename(self.file(&format!("{}.starting", self.project)), self.file(&format!("{}.synced", self.project)));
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
