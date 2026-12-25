//! What the hook and the worker share, in the private state folder: the locks, what the last sync covered and the words
//! waiting for the next Stop.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;

use hook_file_rules::git_refs::git_dirs;
use kit_base::private_dir::{private_dir, read_private, write_replacing};
use kit_base::{repo_fs, Env};
use serde_json::{json, Value};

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

/// Where a data repo stands, read from its files: its HEAD and the remote's branch as last fetched or pushed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refs {
    head: String,
    remote: String,
}

impl Refs {
    pub fn of(data_root: &str) -> Refs {
        let name = format!("refs/remotes/origin/{}", repo_fs::branch(data_root));
        let read = |file: &str| git_dirs(data_root).and_then(|dirs| fs::read_to_string(format!("{}/{file}", dirs.common)).ok()).unwrap_or_default();
        let loose = read(&name).trim().to_string();
        let packed = || read("packed-refs").lines().find_map(|line| line.strip_suffix(&name).map(|sha| sha.trim().to_string())).unwrap_or_default();
        Refs { head: repo_fs::head_commit(data_root), remote: if loose.is_empty() { packed() } else { loose } }
    }
}

impl State {
    pub fn new(project: &str, data_root: &str, env: &Env) -> State {
        State { dir: private_dir(FOLDER, env), project: key(project), repo: key(data_root) }
    }

    fn file(&self, name: &str) -> String {
        format!("{}/{name}", self.dir)
    }

    fn lock_file(&self, name: &str) -> io::Result<File> {
        if self.dir.is_empty() {
            return Err(io::Error::other("there is no private state folder"));
        }
        OpenOptions::new().write(true).create(true).truncate(false).open(self.file(name))
    }

    /// Waits for the repo's one run, which the system ends with the process that holds it. `None` when another worker of
    /// this project already waits: it reads what is wanted only when its turn comes, so it covers this one.
    pub fn turn(&self) -> io::Result<Option<File>> {
        let next = self.lock_file(&format!("{}.next", self.project))?;
        match next.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        let run = self.lock_file(&format!("{}.run", self.repo))?;
        run.lock()?;
        // One that was killed leaves its note.
        self.note_waiting(None);
        Ok(Some(run))
    }

    /// Keeps the step the repo's run waits for, or that it goes on.
    pub fn note_waiting(&self, note: Option<&Value>) {
        let name = format!("{}.waiting", self.repo);
        match note {
            Some(note) => drop(write_replacing(&self.dir, &name, &note.to_string())),
            None => drop(fs::remove_file(self.file(&name))),
        }
    }

    /// The step the repo's run waits for. A note whose run is gone, as after a power cut, counts for nothing.
    pub fn waiting(&self) -> Option<Value> {
        let note = serde_json::from_str(&read_private(&self.file(&format!("{}.waiting", self.repo)))).ok()?;
        let run = self.lock_file(&format!("{}.run", self.repo)).ok()?;
        matches!(run.try_lock(), Err(TryLockError::WouldBlock)).then_some(note)
    }

    /// The signature of the store the run being started is to cover.
    pub fn starting(&self, signature: &str) {
        write_replacing(&self.dir, &format!("{}.starting", self.project), signature);
    }

    pub fn wanted(&self) -> String {
        read_private(&self.file(&format!("{}.starting", self.project)))
    }

    /// A run that ended well covered this signature, with the repo at `refs` when it began.
    pub fn synced(&self, signature: &str, refs: &Refs) {
        write_replacing(&self.dir, &format!("{}.synced", self.project), &format!("{signature}\n{} {}", refs.head, refs.remote));
    }

    /// True when nothing is left to do for a store of this signature: a run covered it, and the repo is level with its
    /// remote or stands where that run found nothing to push.
    pub fn covers(&self, signature: &str, refs: &Refs) -> bool {
        let last = read_private(&self.file(&format!("{}.synced", self.project)));
        let Some((covered, stood)) = last.split_once('\n') else { return false };
        covered == signature && (refs.head == refs.remote || stood == format!("{} {}", refs.head, refs.remote))
    }

    fn said(&self) -> Option<Value> {
        serde_json::from_str(&read_private(&self.file(&format!("{}.said", self.project)))).ok()
    }

    /// Leaves words for the next Stop, which `refuse` holds. A waiting refusal still holds it when the failure repeats and
    /// is dropped once a run ended well.
    pub fn leave(&self, text: &str, refuse: bool, failed: bool) {
        let waiting = self.said().is_some_and(|said| said["refuse"] == true);
        if !text.is_empty() {
            let said = json!({ "text": text, "refuse": refuse || (failed && waiting) });
            write_replacing(&self.dir, &format!("{}.said", self.project), &said.to_string());
        } else if waiting {
            self.take();
        }
    }

    /// The words a run left, once.
    pub fn take(&self) -> Option<Value> {
        let said = self.said()?;
        let _ = fs::remove_file(self.file(&format!("{}.said", self.project)));
        Some(said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    fn state(temp: &TempDir, project: &str) -> State {
        let mut env = Env::default();
        for name in ["HOME", "USERPROFILE", "TMPDIR", "TEMP", "TMP", "LOCALAPPDATA"] {
            env.set(name, &temp.path(""));
        }
        State::new(project, "data", &env)
    }

    #[test]
    fn one_run_at_a_time_and_a_run_that_ended_blocks_nothing() {
        let temp = TempDir::new("sync-lock");
        let first = state(&temp, "one").turn().expect("the lock").expect("the first run");
        let (began, begins) = channel();
        std::thread::scope(|scope| {
            let (began, two) = (began, state(&temp, "two"));
            scope.spawn(move || {
                let _run = two.turn().expect("the lock").expect("the second run");
                began.send(()).expect("told");
            });
            assert!(begins.recv_timeout(Duration::from_millis(300)).is_err(), "the second waits");
            // The file stays, as after a worker that was killed; only the hold on it goes.
            drop(first);
            begins.recv_timeout(Duration::from_secs(20)).expect("the second runs");
        });
        assert!(state(&temp, "one").turn().expect("the lock").is_some());
    }

    #[test]
    fn a_note_of_a_step_counts_for_every_project_while_its_run_lives() {
        let temp = TempDir::new("sync-waits");
        let run = state(&temp, "one").turn().expect("the lock").expect("the run");
        let note = json!({ "step": "git commit" });
        state(&temp, "one").note_waiting(Some(&note));
        assert_eq!(state(&temp, "two").waiting(), Some(note));
        // The worker was killed: its lock went, its note stayed.
        drop(run);
        assert_eq!(state(&temp, "two").waiting(), None);
        let _next = state(&temp, "one").turn().expect("the lock").expect("the next run");
        assert_eq!(state(&temp, "two").waiting(), None, "it is no step of this run");
    }

    #[test]
    fn a_second_worker_of_a_project_leaves_the_work_to_the_one_that_waits() {
        let temp = TempDir::new("sync-next");
        let first = state(&temp, "one").turn().expect("the lock").expect("the first run");
        std::thread::scope(|scope| {
            let waiting = scope.spawn(|| state(&temp, "one").turn().expect("the lock").is_some());
            let mut left = false;
            for _ in 0..200 {
                std::thread::sleep(Duration::from_millis(50));
                // Until the thread above waits this one would be the one to wait, so the look is taken without waiting.
                let next = state(&temp, "one").lock_file("one.next").expect("the file");
                left = matches!(next.try_lock(), Err(TryLockError::WouldBlock));
                if left {
                    break;
                }
            }
            assert!(left && state(&temp, "one").turn().expect("the lock").is_none());
            drop(first);
            assert!(waiting.join().expect("the waiting run"));
        });
    }

    #[test]
    fn commits_somebody_left_unpushed_are_not_covered() {
        let temp = TempDir::new("sync-covers");
        let state = state(&temp, "one");
        let at = |head: &str, remote: &str| Refs { head: head.to_string(), remote: remote.to_string() };
        state.synced("s", &at("a", "a"));
        assert!(state.covers("s", &at("a", "a")) && state.covers("s", &at("b", "b")) && !state.covers("t", &at("a", "a")));
        assert!(!state.covers("s", &at("b", "a")));
        // Only behind the remote, or without one: a run looked at it and had nothing to push.
        state.synced("s", &at("a", "b"));
        assert!(state.covers("s", &at("a", "b")) && !state.covers("s", &at("c", "b")));
    }

    #[test]
    fn a_waiting_refusal_outlives_a_repeat_and_ends_with_a_good_run() {
        let temp = TempDir::new("sync-said");
        let state = state(&temp, "one");
        state.leave("it failed", true, true);
        state.leave("it failed", false, true);
        assert_eq!(state.take(), Some(json!({ "text": "it failed", "refuse": true })));
        state.leave("it failed", true, true);
        state.leave("", false, false);
        assert_eq!(state.take(), None);
    }
}
