//! Commits a store some seconds after the page changed it, one commit for all changes of a burst. It never pushes, and a
//! failure of git is said on the error output: the change stands in the store either way.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use std::collections::BTreeSet;
use kit_base::exec::git_try;
use kit_base::Env;

const DELAY: Duration = Duration::from_secs(4);
const DELAY_ENV: &str = "KIT_API_AUTOCOMMIT_DELAY_MS";
const OFF_ENV: &str = "KIT_API_AUTOCOMMIT";

struct Burst {
    labels: Vec<String>,
    paths: BTreeSet<String>,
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
    pub fn want(self: &Arc<Commits>, ai_dir: &str, label: &str, paths: Vec<String>) {
        if paths.is_empty() || self.env.get(OFF_ENV) == Some("0") {
            return;
        }
        let due = Instant::now() + self.delay;
        let is_first = {
            let mut waiting = self.waiting();
            let burst = waiting.entry(ai_dir.to_string()).or_insert_with(|| Burst { labels: Vec::new(), paths: BTreeSet::new(), due });
            burst.paths.extend(paths);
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
        const ATTEMPTS: u32 = 3;
        for attempt in 1..=ATTEMPTS {
            let Some(mut burst) = self.waiting().remove(dir) else { return };
            let Err(why) = commit(dir, &burst.labels, &burst.paths, &self.env) else { return };
            if attempt == ATTEMPTS {
                eprintln!("[web] {dir} failed after {attempt} attempts for {:?}: {}", burst.paths, why.trim());
                return;
            }
            // Keep the commit turn through the bounded retry so end() waits for it.
            // Writers can still add paths while Git runs or the index is busy.
            let delay = Duration::from_millis(250 * u64::from(attempt));
            {
                let mut waiting = self.waiting();
                if let Some(newer) = waiting.remove(dir) {
                    burst.labels.extend(newer.labels);
                    burst.paths.extend(newer.paths);
                }
                burst.due = Instant::now() + delay;
                waiting.insert(dir.to_string(), burst);
            }
            thread::sleep(delay);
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

/// Use literal paths relative to the store, including when it is a junction into a shared repo.
fn commit(dir: &str, labels: &[String], paths: &BTreeSet<String>, env: &Env) -> Result<(), String> {
    if !git_try(&["rev-parse", "--show-toplevel"], dir, env).ok {
        return Ok(());
    }
    let mut files = Vec::new();
    for path in paths {
        let Ok(file) = std::path::Path::new(path).strip_prefix(dir) else {
            eprintln!("[web] skipping path outside store: {path}");
            continue;
        };
        if file.components().next().is_none() || file.components().any(|part| !matches!(part, std::path::Component::Normal(_))) || kit_base::local_files::is_dir(path) {
            eprintln!("[web] skipping invalid store file: {path}");
            continue;
        }
        let name = file.to_str().ok_or("invalid file name")?;
        // Include tracked deletions, but skip ignored files and vanished untracked tickets.
        let listed = git_try(&["--literal-pathspecs", "ls-files", "--cached", "--others", "--exclude-standard", "--", name], dir, env);
        if !listed.ok {
            return Err(listed.out);
        }
        if listed.out.is_empty() {
            continue;
        }
        files.push(name);
    }
    if files.is_empty() {
        return Ok(());
    }
    let git = |args: &[&str]| {
        let done = git_try(&[&["--literal-pathspecs"][..], args, &["--"], &files].concat(), dir, env);
        if done.ok { Ok(done.out) } else { Err(done.out) }
    };
    git(&["add"])?;
    if git(&["status", "--porcelain"])?.trim().is_empty() {
        return Ok(());
    }
    let what = if let [one] = labels { one.clone() } else { format!("{} api writes", labels.len()) };
    git(&["commit", "--only", "-m", &format!("ui: {what} [no-log: api write]")]).map(drop)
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
    fn a_locked_index_keeps_the_file_and_label_for_retry() {
        let root = repo("retry");
        let (commits, ai) = (commits(false), root.join(".ai"));
        let lock = root.join(".git/index.lock");
        fs::write(&lock, "").unwrap();
        fs::write(ai.join("page"), "edit").unwrap();
        commits.want(&ai.to_string_lossy(), "edit page", vec![ai.join("page").to_string_lossy().into_owned()]);
        let worker = Arc::clone(&commits);
        let done = thread::spawn(move || worker.end());
        // A retry is queued with a short delay, unlike the initial one-minute debounce.
        while !done.is_finished() {
            if commits.waiting().values().any(|burst| burst.due < Instant::now() + Duration::from_secs(5)) {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        fs::remove_file(lock).unwrap();
        done.join().unwrap();
        assert_eq!(git(&root, &["log", "-1", "--format=%s"]), "ui: edit page [no-log: api write]");
        assert_eq!(git(&root, &["show", "HEAD:.ai/page"]), "edit");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ignored_and_outside_files_do_not_block_the_page() {
        let root = repo("skip");
        let (commits, ai) = (commits(false), root.join(".ai"));
        fs::write(ai.join(".gitignore"), "ignored\n").unwrap();
        let paths = [ai.join("page"), ai.join("ignored"), root.join("outside")].map(|file| {
            fs::write(&file, "edit").unwrap();
            file.to_string_lossy().into_owned()
        });
        commits.want(&ai.to_string_lossy(), "edit", paths.into());
        commits.end();
        assert_eq!(git(&root, &["show", "--name-only", "--format=", "HEAD"]), ".ai/page");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_burst_is_one_commit_of_the_store_alone() {
        let root = repo("burst");
        let (commits, ai) = (commits(false), root.join(".ai"));
        for file in ["edited", "removed", "staged"] {
            fs::write(ai.join(file), "old\n").unwrap();
        }
        git(&root, &["add", ".ai"]);
        git(&root, &["commit", "-qm", "seed"]);
        fs::write(ai.join("edited"), "new\n").unwrap();
        fs::remove_file(ai.join("removed")).unwrap();
        fs::write(ai.join("untracked"), "new\n").unwrap();
        fs::write(ai.join("staged"), "new\n").unwrap();
        git(&root, &["add", ".ai/staged"]);
        fs::create_dir(ai.join("tickets")).unwrap();
        let cwd = root.to_string_lossy().into_owned();
        let env = Env::from_pairs([("CLAUDE_HOME", cwd.as_str())]);
        let call = kit_store::command::Call::new(vec![], cwd.clone(), env, cwd.clone(), 0);
        for name in ["a", "b"] {
            fs::write(ai.join(format!("tickets/{name}.md")), format!("---\nid: {name}\n---\n\n## History\n")).unwrap();
            let changes = kit_store::store_writes::Changes::begin();
            let said = kit_t::page::Said { author: "viewer".into(), text: "hello".into() };
            kit_t::page::comment(&call, &cwd, name, &said).unwrap();
            commits.want(&ai.to_string_lossy(), &format!("comment {name}"), changes.finish());
        }
        fs::write(root.join("unrelated.txt"), "y\n").unwrap();
        commits.flush();
        assert_eq!(git(&root, &["log", "--format=%s"]), "ui: 2 api writes [no-log: api write]\nseed\nroot");
        assert_eq!(git(&root, &["show", "--name-only", "--format=", "HEAD"]), ".ai/tickets/a.md\n.ai/tickets/b.md");
        assert_eq!(git(&root, &["diff", "--cached", "--name-only"]), ".ai/staged");
        assert_eq!(git(&root, &["diff", "--name-only"]), ".ai/edited\n.ai/removed");
        assert_eq!(git(&root, &["ls-files", "--others", "--", ".ai"]), ".ai/untracked");
        assert!(git(&root, &["status", "--porcelain"]).contains("unrelated.txt"));

        fs::write(ai.join("c.md"), "x\n").unwrap();
        commits.want(&ai.to_string_lossy(), "comment c", vec![ai.join("c.md").to_string_lossy().into_owned()]);
        commits.flush();
        commits.want(&ai.to_string_lossy(), "nothing changed", vec![ai.join("c.md").to_string_lossy().into_owned()]);
        commits.flush();
        assert_eq!(git(&root, &["log", "-1", "--format=%s"]), "ui: comment c [no-log: api write]");

        commits.end();
        fs::write(ai.join("d.md"), "x\n").unwrap();
        commits.want(&ai.to_string_lossy(), "comment d", vec![ai.join("d.md").to_string_lossy().into_owned()]);
        assert_eq!(git(&root, &["log", "-1", "--format=%s"]), "ui: comment d [no-log: api write]", "nobody waits any more");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nothing_is_committed_when_it_is_off_or_there_is_no_repository() {
        let root = repo("off");
        fs::write(root.join(".ai/c.md"), "c\n").unwrap();
        let off = commits(true);
        off.want(&root.join(".ai").to_string_lossy(), "comment c", vec!["c.md".into()]);
        assert!(off.waiting().is_empty());
        assert_eq!(git(&root, &["log", "--format=%s"]), "root");
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(commit(&root.to_string_lossy(), &["x".into()], &BTreeSet::new(), &Env::from_process()), Ok(()));
    }
}
