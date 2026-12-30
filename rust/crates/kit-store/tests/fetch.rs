//! A repo counts as fetched only when a fetch of it succeeded. The gits run one after the other.

use kit_base::Env;
use kit_store::git_state::{fetch_due, fetch_repos, format_wip, wip_summary};

const MINUTE_MS: i64 = 60_000;
const START_MS: i64 = 1_800_000_000_000;

/// A temp folder, removed when the test ends.
struct TempDir(std::path::PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("kit-store-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a temp folder");
        TempDir(dir)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn repo(dir: &TempDir, name: &str, remote: Option<&str>) -> String {
    let path = dir.path(name);
    let git = |args: &[&str]| {
        let done = std::process::Command::new("git").args(args).current_dir(&path).output().expect("git runs");
        assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
    };
    std::fs::create_dir_all(&path).expect("a folder");
    git(&["init", "-q"]);
    if let Some(url) = remote {
        git(&["remote", "add", "origin", url]);
    }
    path
}

#[test]
fn a_fetch_that_failed_is_tried_again_after_a_short_pause() {
    let dir = TempDir::new("fetch-failed");
    let (env, kit) = (Env::from_process(), dir.path("kit"));
    let mine = repo(&dir, "mine", Some("../nowhere.git"));
    let due = |after: i64| fetch_due(&mine, START_MS + after, &env, &kit);
    fetch_repos(std::slice::from_ref(&mine), START_MS, MINUTE_MS as u64, &env, &kit);
    assert!(!due(1_000), "not at the next event");
    assert!(due(3 * MINUTE_MS), "a failed fetch is no fetch");
}

/// An empty `.git` below a folder whose `.git` names a share: git itself goes on to the share.
#[test]
fn no_git_is_started_for_a_repository_on_another_machine() {
    let dir = TempDir::new("fetch-far");
    let (env, kit) = (Env::from_process(), dir.path("kit"));
    std::fs::create_dir_all(dir.path("pointed/nested/.git")).expect("folders");
    std::fs::write(dir.path("pointed/.git"), "gitdir: //kit-no-such-host.invalid/share/git\n").expect("a pointer");
    let nested = dir.path("pointed/nested");
    fetch_repos(std::slice::from_ref(&nested), START_MS, MINUTE_MS as u64, &env, &kit);
    assert!(fetch_due(&nested, START_MS + 3 * MINUTE_MS, &env, &kit), "it is not taken for fetched");
    let wip = wip_summary(&nested, &env);
    assert!(!wip.clean && wip.dirty.is_empty() && env.starts() == 0, "{wip:?}");
    assert!(format_wip("it", 1, 1, &wip).starts_with("it: not checked, its repository is broken or leads to another machine"), "{wip:?}");
}

#[test]
fn a_repository_git_does_not_tell_of_is_not_called_clean() {
    let dir = TempDir::new("wip-unread");
    let env = Env::from_process();
    let mine = repo(&dir, "mine", None);
    let told = |path: &str| format_wip("it", 1, 1, &wip_summary(path, &env));
    assert_eq!(told(&mine), "it: clean + pushed", "one with no commit yet");
    std::fs::create_dir_all(dir.path("bare")).expect("a folder");
    assert_eq!(told(&dir.path("bare")), "it: not checked, no repository holds it, so git was not started");
    std::fs::write(dir.path("mine/.git/config"), "[core\n").expect("a broken setting");
    assert!(told(&mine).starts_with("it: not checked, git failed (fatal: "), "{}", told(&mine));
}

#[test]
fn a_fetch_that_succeeded_holds_for_five_minutes() {
    let dir = TempDir::new("fetch-held");
    let (env, kit) = (Env::from_process(), dir.path("kit"));
    let mine = repo(&dir, "mine", None);
    fetch_repos(std::slice::from_ref(&mine), START_MS, MINUTE_MS as u64, &env, &kit);
    assert!(!fetch_due(&mine, START_MS + 3 * MINUTE_MS, &env, &kit));
    assert!(fetch_due(&mine, START_MS + 5 * MINUTE_MS, &env, &kit));
}
