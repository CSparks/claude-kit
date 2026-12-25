//! A temporary data repo with a bare remote, for the tests of the sync.

use std::process::Command;

use hook_parity::Side;
use kit_base::Env;

pub const NOW_MS: i64 = 1_800_000_000_000;

pub fn git(dir: &str, args: &[&str]) -> String {
    let ran = Command::new("git").args(["-C", dir]).args(args).output().expect("git");
    assert!(ran.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&ran.stderr));
    String::from_utf8_lossy(&ran.stdout).trim().to_string()
}

/// A project whose `.ai` is its own subtree of a data repo with a bare remote.
pub fn fixture(label: &str) -> (String, Side, String, String, Env) {
    let side = Side::new(label);
    let project = format!("{}/project", side.dir);
    std::fs::create_dir_all(&project).expect("project");
    git(&project, &["init", "-q", "-b", "main"]);
    let data = format!("{}/data", side.dir);
    let remote = format!("{}/remote.git", side.dir);
    let store = format!("{data}/projects/one");
    std::fs::create_dir_all(&store).expect("store");
    std::fs::create_dir_all(format!("{data}/projects/two")).expect("other store");
    std::fs::create_dir_all(&remote).expect("remote");
    git(&remote, &["init", "-q", "--bare", "-b", "main"]);
    git(&data, &["init", "-q", "-b", "main"]);
    for (name, value) in [("user.name", "t"), ("user.email", "t@t"), ("commit.gpgsign", "false"), ("core.autocrlf", "false")] {
        git(&data, &["config", name, value]);
    }
    std::fs::write(format!("{store}/config.yml"), "ids:\n  key: \"ONE\"\n").expect("config");
    git(&data, &["add", "-A"]);
    git(&data, &["commit", "-q", "-m", "seed"]);
    git(&data, &["remote", "add", "origin", &remote]);
    git(&data, &["push", "-q", "-u", "origin", "main"]);
    link(&store, &format!("{project}/.ai"));
    std::fs::write(format!("{store}/SESSION.md"), "state\n").expect("session");
    std::fs::write(format!("{data}/projects/two/theirs.md"), "in flight\n").expect("other project");
    let env = side.env.iter().fold(Env::default(), |mut env, (name, value)| {
        env.set(name, value);
        env
    });
    (project, side, data, remote, env)
}

#[cfg(windows)]
pub fn link(target: &str, at: &str) {
    let windows = |p: &str| p.replace('/', "\\");
    let made = Command::new("cmd").args(["/c", "mklink", "/J", &windows(at), &windows(target)]).output().expect("mklink");
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
}

#[cfg(unix)]
pub fn link(target: &str, at: &str) {
    std::os::unix::fs::symlink(target, at).expect("link");
}

pub fn alert(side: &Side) -> String {
    std::fs::read_to_string(format!("{}/.claude/data-sync/alert.txt", side.env.get("HOME").unwrap_or(""))).unwrap_or_default()
}
