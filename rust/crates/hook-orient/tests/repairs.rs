//! The two sections that touch the machine: the memory link a start makes, and the dead git locks it names.

mod common;

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use common::{now_ms, Fixture, NOW};
use hook_session_rules::process_tree::Proc;
use hook_orient::memory::{self, Action};
use hook_orient::{locks, Ctx};
use hook_parity::node;
use serde_json::json;

fn resolved(path: &str) -> Option<String> {
    kit_base::jspath::realpath(path).map(|p| p.to_lowercase())
}

#[test]
fn memory_is_linked_only_when_nothing_would_be_lost() {
    let fixture = Fixture::new("repair-memory");
    let claude = fixture.dir.path("home/.claude");
    let env = fixture.call().env("CLAUDE_HOME", &claude).build().env;
    let bare = fixture.dir.path("bare");
    fixture.dir.write("bare/.keep", "");
    assert_eq!(memory::unify(&env, &bare), Action::None);

    let repo = fixture.dir.path("repo");
    fixture.dir.write("repo/.claude/memory/MEMORY.md", "# committed\n");
    let held = memory::memory_of(&env, &repo);
    assert!(memory::banner(&env, &repo).expect("healed").starts_with("!! MEMORY LINK HEALED: "));
    assert_eq!(resolved(&held.harness), resolved(&held.repo));
    fs::write(format!("{}/note.md", held.harness), "x\n").expect("written through the link");
    assert!(Path::new(&held.repo).join("note.md").exists());
    assert_eq!(memory::unify(&env, &repo), Action::None, "a second start changes nothing");
    let javascript = node(
        "process.env.CLAUDE_HOME = input.home; const m = await import('./hooks/memory-link.mjs'); print(m.memoryUnification(input.root).status);",
        &json!({ "home": claude, "root": repo }),
    );
    assert_eq!(javascript, json!("unified"));

    let other = fixture.dir.path("other");
    fixture.dir.write("other/.claude/memory/MEMORY.md", "# committed\n");
    fixture.dir.write("gone/.keep", "");
    let held = memory::memory_of(&env, &other);
    fs::create_dir_all(Path::new(&held.harness).parent().expect("parent")).expect("made");
    #[cfg(windows)]
    junction::create(fixture.dir.path("gone"), &held.harness).expect("linked");
    #[cfg(not(windows))]
    std::os::unix::fs::symlink(fixture.dir.path("gone"), &held.harness).expect("linked");
    fs::remove_file(fixture.dir.path("gone/.keep")).expect("removed");
    fs::remove_dir(fixture.dir.path("gone")).expect("removed");
    assert_eq!(memory::unify(&env, &other), Action::Linked, "a dangling link is replaced");

    let empty = fixture.dir.path("empty");
    fixture.dir.write("empty/.claude/memory/MEMORY.md", "# committed\n");
    fs::create_dir_all(memory::memory_of(&env, &empty).harness).expect("made");
    assert_eq!(memory::unify(&env, &empty), Action::Linked, "an empty folder is replaced");

    let split = fixture.dir.path("split");
    fixture.dir.write("split/.claude/memory/MEMORY.md", "# committed\n");
    let local = memory::memory_of(&env, &split).harness;
    fs::create_dir_all(&local).expect("made");
    fs::write(format!("{local}/MEMORY.md"), "# local only\n").expect("written");
    let banner = memory::banner(&env, &split).expect("warns");
    assert!(banner.starts_with("!! MEMORY SPLIT: ") && banner.contains("then link: "), "{banner}");
    assert!(!fs::symlink_metadata(&local).expect("there").file_type().is_symlink());
    assert_eq!(fs::read_to_string(format!("{local}/MEMORY.md")).expect("kept"), "# local only\n");
}

/// Ages in days, so no git that happens to run on this machine could hold these.
const DAY_MINUTES: u64 = 24 * 60;

fn aged(path: &str, minutes: u64) {
    let file = fs::File::options().write(true).open(path).expect("opens");
    file.set_modified(SystemTime::now() - Duration::from_secs(minutes * 60)).expect("aged");
}

#[test]
fn a_lock_no_running_git_can_hold_is_named_and_left() {
    let fixture = Fixture::new("repair-locks");
    fixture.git(&["init", "-q"]);
    let repo = fixture.dir.path("repo");
    fixture.dir.write("repo/.git/refs/heads/topic.lock", "");
    fixture.dir.write("repo/.git/index.lock", "");
    fixture.dir.write("repo/.git/HEAD.lock", "");
    for (name, minutes) in [("repo/.git/refs/heads/topic.lock", 30 * DAY_MINUTES), ("repo/.git/index.lock", 40 * DAY_MINUTES), ("repo/.git/HEAD.lock", 1)] {
        aged(&fixture.dir.path(name), minutes);
    }
    let call = fixture.call().build();
    let printed = || locks::lines(&Ctx::new(&call, &NOW), &repo);
    assert_eq!(printed().len(), 1, "the start waits for no look at the processes");
    assert!(NOW.news("s1", call.clock.now_ms)[0].starts_with("OLD GIT LOCKS: "));
    let lines = printed();
    assert!(lines[0].starts_with("!! STALE GIT LOCK: 2 lock file(s) in "), "{lines:?}");
    assert!(lines[1].contains("index.lock (40 days old)"), "{lines:?}");
    assert!(lines[2].contains("topic.lock (30 days old)"), "{lines:?}");
    assert!(Path::new(&repo).join(".git/index.lock").exists(), "nothing is removed");
    assert_eq!(call.env.starts(), 0);

    let now = now_ms();
    let git = |command: &str| Proc { pid: std::process::id(), name: "git.exe".to_string(), command: command.to_string(), ..Proc::default() };
    assert!(locks::stale_lines(&repo, locks::old_locks(&repo, now), &[git("git commit")], now).is_empty());
    assert_eq!(locks::stale_lines(&repo, locks::old_locks(&repo, now), &[git("git fsmonitor--daemon run")], now).len(), 3);
}
