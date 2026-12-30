//! Commits a store some seconds after the page changed it, one commit for all changes of a burst. It never pushes, and a
//! failure of git is said on the error output: the change stands in the store either way.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use hook_file_rules::data_repo::{is_data_repo, DATA_PROJECTS_DIR};
use kit_base::exec::git_try;
use kit_base::Env;

const DELAY: Duration = Duration::from_secs(4);
const DELAY_ENV: &str = "KIT_API_AUTOCOMMIT_DELAY_MS";
const OFF_ENV: &str = "KIT_API_AUTOCOMMIT";

struct Burst {
    labels: Vec<String>,
    due: Instant,
}

pub struct Commits {
    env: Env,
    delay: Duration,
    /// By store folder.
    waiting: Mutex<HashMap<String, Burst>>,
    /// Held while a commit is made, so that whoever flushes waits for one that already runs.
    committing: Mutex<()>,
    /// Nobody waits for a later commit any more: each is made at once.
    is_ending: AtomicBool,
}

impl Commits {
    pub fn new(env: &Env) -> Arc<Commits> {
        let delay = env.get(DELAY_ENV).and_then(|text| text.parse().ok()).map_or(DELAY, Duration::from_millis);
        Arc::new(Commits { env: env.clone(), delay, waiting: Mutex::default(), committing: Mutex::default(), is_ending: AtomicBool::new(false) })
    }

    fn waiting(&self) -> MutexGuard<'_, HashMap<String, Burst>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Has the store `ai_dir` committed when no further change came for a while.
    pub fn want(self: &Arc<Commits>, ai_dir: &str, label: &str) {
        if self.env.get(OFF_ENV) == Some("0") {
            return;
        }
        let due = Instant::now() + self.delay;
        let is_first = {
            let mut waiting = self.waiting();
            let burst = waiting.entry(ai_dir.to_string()).or_insert_with(|| Burst { labels: Vec::new(), due });
            burst.labels.push(label.to_string());
            burst.due = due;
            burst.labels.len() == 1
        };
        if self.is_ending.load(Ordering::SeqCst) {
            return self.flush();
        }
        if !is_first {
            return;
        }
        let (own, dir) = (Arc::clone(self), ai_dir.to_string());
        if thread::Builder::new().name("web-commit".into()).spawn(move || own.commit_when_due(&dir)).is_err() {
            self.flush();
        }
    }

    fn commit_when_due(&self, dir: &str) {
        loop {
            let Some(due) = self.waiting().get(dir).map(|burst| burst.due) else { return };
            let left = due.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            thread::sleep(left);
        }
        self.commit_now(dir);
    }

    fn commit_now(&self, dir: &str) {
        let _turn = self.committing.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(burst) = self.waiting().remove(dir) else { return };
        if let Err(why) = commit(dir, &burst.labels, &self.env) {
            eprintln!("[web] {dir} was not committed: {}", why.trim());
        }
    }

    /// Commits all that waits, now, and ends no sooner than a commit that already runs.
    fn flush(&self) {
        let dirs: Vec<String> = self.waiting().keys().cloned().collect();
        for dir in dirs {
            self.commit_now(&dir);
        }
        drop(self.committing.lock());
    }

    /// Commits all that waits; what is wanted from now on is committed at once.
    pub fn end(&self) {
        self.is_ending.store(true, Ordering::SeqCst);
        self.flush();
    }
}

/// The repository of a store and the one folder a commit takes in: in the shared data repository other sessions change the
/// other projects at the same time. None outside a repository.
fn scope(dir: &str, env: &Env) -> Option<(String, String)> {
    let said = |what: &str| Some(git_try(&["rev-parse", what], dir, env)).filter(|done| done.ok).map(|done| done.out.trim().to_string());
    let (root, inside) = (said("--show-toplevel")?, said("--show-prefix")?);
    let inside = inside.trim_end_matches('/');
    let own = inside.strip_prefix(DATA_PROJECTS_DIR).and_then(|rest| rest.strip_prefix('/')).and_then(|rest| rest.split('/').next());
    let folder = match own.filter(|name| !name.is_empty() && is_data_repo(&root, env)) {
        Some(name) => format!("{DATA_PROJECTS_DIR}/{name}"),
        None if inside.is_empty() => ".".to_string(),
        None => inside.to_string(),
    };
    Some((root, folder))
}

fn commit(dir: &str, labels: &[String], env: &Env) -> Result<(), String> {
    let Some((root, folder)) = scope(dir, env) else { return Ok(()) };
    let git = |args: &[&str]| {
        let done = git_try(args, &root, env);
        if done.ok { Ok(done.out) } else { Err(done.out) }
    };
    git(&["add", "--", &folder])?;
    if git(&["status", "--porcelain", "--", &folder])?.trim().is_empty() {
        return Ok(());
    }
    let what = if let [one] = labels { one.clone() } else { format!("{} api writes", labels.len()) };
    git(&["commit", "-m", &format!("ui: {what} [no-log: api write]"), "--", &folder]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn git(root: &Path, args: &[&str]) -> String {
        git_try(args, &root.to_string_lossy(), &Env::from_process()).out.trim().to_string()
    }

    fn repo(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("kit-web-commit-{name}-{}", std::process::id()));
        fs::create_dir_all(root.join(".ai")).unwrap();
        for args in [&["init", "-q"][..], &["config", "user.email", "test@example.com"], &["config", "user.name", "test"], &["commit", "-q", "--allow-empty", "-m", "root"]] {
            git(&root, args);
        }
        root
    }

    fn commits(off: bool) -> Arc<Commits> {
        let mut env = Env::from_process();
        env.set(DELAY_ENV, "60000");
        env.set(OFF_ENV, if off { "0" } else { "1" });
        Commits::new(&env)
    }

    #[test]
    fn a_burst_is_one_commit_of_the_store_alone() {
        let root = repo("burst");
        let (commits, ai) = (commits(false), root.join(".ai"));
        for name in ["a", "b"] {
            fs::write(ai.join(format!("{name}.md")), "x\n").unwrap();
            commits.want(&ai.to_string_lossy(), &format!("comment {name}"));
        }
        fs::write(root.join("unrelated.txt"), "y\n").unwrap();
        commits.flush();
        assert_eq!(git(&root, &["log", "--format=%s"]), "ui: 2 api writes [no-log: api write]\nroot");
        assert_eq!(git(&root, &["show", "--name-only", "--format=", "HEAD"]), ".ai/a.md\n.ai/b.md");
        assert!(git(&root, &["status", "--porcelain"]).contains("unrelated.txt"));

        fs::write(ai.join("c.md"), "x\n").unwrap();
        commits.want(&ai.to_string_lossy(), "comment c");
        commits.flush();
        commits.want(&ai.to_string_lossy(), "nothing changed");
        commits.flush();
        assert_eq!(git(&root, &["log", "-1", "--format=%s"]), "ui: comment c [no-log: api write]");

        commits.end();
        fs::write(ai.join("d.md"), "x\n").unwrap();
        commits.want(&ai.to_string_lossy(), "comment d");
        assert_eq!(git(&root, &["log", "-1", "--format=%s"]), "ui: comment d [no-log: api write]", "nobody waits any more");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nothing_is_committed_when_it_is_off_or_there_is_no_repository() {
        let root = repo("off");
        fs::write(root.join(".ai/c.md"), "c\n").unwrap();
        let off = commits(true);
        off.want(&root.join(".ai").to_string_lossy(), "comment c");
        assert!(off.waiting().is_empty());
        assert_eq!(git(&root, &["log", "--format=%s"]), "root");
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(commit(&root.to_string_lossy(), &["x".into()], &Env::from_process()), Ok(()));
    }
}
