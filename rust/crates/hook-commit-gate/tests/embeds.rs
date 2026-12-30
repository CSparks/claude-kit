//! A commit of a file that Rust source embeds, judged from what each source was last seen to embed. Each test starts
//! at most 150 git calls, all of them waited for.

use hook_commit_gate::{EmbedList, CHECK};
use hook_core::testing::TEST_NOW_MS;
use hook_core::{Answer, Check};
use kit_background_facts::{Facts, Job};
use serde_json::Value;
use tree_changes::testing::Repo;

/// A crate whose source embeds nothing, with `data.txt` staged, and the folder its embeds are kept in.
fn repo() -> Repo {
    let mut repo = Repo::new();
    repo.env.set("CLAUDE_KIT_CACHE_DIR", &repo.dir.path("cache"));
    repo.write("Cargo.toml", "[package]\nname = \"c\"\n");
    repo.write("src/lib.rs", "fn f() {}\n");
    repo.commit();
    repo.write("data.txt", "x\n");
    repo.git(&["add", "--", "data.txt"]);
    repo
}

fn refused(repo: &Repo) -> bool {
    let call = repo.event("PreToolUse", "S1", "commit", "git commit -m \"x KIT-T1 [commit-foreign: test]\" -- data.txt");
    CHECK.run(&call).expect("the check runs").refusal.is_some_and(|text| text.contains("is embedded by"))
}

/// Sources enough that a commit does not read them all.
fn many_sources(repo: &Repo) {
    for at in 0..101 {
        repo.write(&format!("src/many/s{at}.rs"), "fn f() {}\n");
    }
}

#[test]
fn a_commit_before_the_list_is_ready_is_judged_as_strictly() {
    const EMBED: &str = "const S: &str = include_str!(\"../data.txt\");\n";
    let repo = repo();
    many_sources(&repo);
    assert!(!refused(&repo));
    repo.write("src/new.rs", EMBED);
    assert!(refused(&repo), "a source git does not track");
    repo.write("src/new.rs", "// data.txt\n");
    assert!(!refused(&repo), "its name alone is no embed");
    repo.write("src/lib.rs", EMBED);
    assert!(refused(&repo), "a changed source git tracks");
    repo.commit();
    repo.write("data.txt", "y\n");
    repo.git(&["add", "--", "data.txt"]);
    assert!(refused(&repo), "a committed source");
    for (name, value) in [("submodule.recurse", "true"), ("color.ui", "always"), ("grep.fullName", "true"), ("core.quotePath", "false")] {
        repo.git(&["config", name, value]);
        assert!(refused(&repo), "{name} set in the repo");
    }
    repo.write("src/lib.rs", "fn f() {}\n");
    repo.commit();
    repo.write("data.txt", "z\n");
    repo.git(&["add", "--", "data.txt"]);
    assert!(!refused(&repo));
    for hidden in ["--assume-unchanged", "--skip-worktree"] {
        repo.git(&["update-index", hidden, "src/lib.rs"]);
        repo.write("src/lib.rs", EMBED);
        assert!(refused(&repo), "a source with {hidden} is read from the work tree");
        repo.write("src/lib.rs", "fn f() {}\n");
    }
    repo.write("src/lib.rs", EMBED);
    for rule in ["src/lib.rs", "src/"] {
        repo.write(".gitignore", &format!("target/\n{rule}\n"));
        assert!(refused(&repo), "a tracked source counts though {rule} is ignored");
    }
    assert!(!std::path::Path::new(&repo.dir.path("cache")).exists(), "nothing was listed by a commit");
}

#[test]
fn the_list_is_made_behind_an_event_and_again_only_when_head_moved() {
    static INLINE: Facts = Facts::starting_with(Job::run);
    static LIST: EmbedList = EmbedList::with(&INLINE);
    let repo = repo();
    many_sources(&repo);
    let now = std::cell::Cell::new(TEST_NOW_MS);
    let after = |event: &str, command: &str| {
        now.set(now.get() + 120_000);
        let mut call = repo.event(event, "S1", "t1", command);
        call.clock.now_ms = now.get();
        assert_eq!(LIST.run(&call).expect("the check runs"), Answer::pass());
        assert_eq!(call.env.starts(), 0, "the run counts apart");
    };
    let made = || {
        let is_there = std::fs::read_dir(repo.dir.path("cache")).is_ok_and(|mut folder| folder.next().is_some());
        std::fs::remove_dir_all(repo.dir.path("cache")).ok();
        is_there
    };
    after("PostToolUse", "ls");
    assert!(!made(), "no git, no look");
    after("PostToolUse", "git status");
    assert!(made());
    after("PostToolUse", "git status");
    assert!(!made(), "HEAD is where it was");
    // A commit that says it needs no test reads nothing, so changed sources would pile past what a commit reads.
    repo.commit();
    after("PostToolUse", "git commit");
    assert!(made(), "a commit moved HEAD");
    repo.write("src/lib.rs", "fn g() {}\n");
    repo.commit();
    // Back past the commit the list was made at.
    repo.git(&["reset", "-q", "--hard", "HEAD~2"]);
    after("PostToolUse", "git pull");
    assert!(made(), "HEAD moved");
}

/// The one file of kept embeds.
fn kept(repo: &Repo) -> (String, Value) {
    let file = std::fs::read_dir(repo.dir.path("cache")).expect("the folder is there").flatten().next().expect("a file").path();
    let value = serde_json::from_slice(&std::fs::read(&file).expect("readable")).expect("json");
    (file.to_string_lossy().into_owned(), value)
}

#[test]
fn an_embed_counts_from_the_commit_after_it_is_written_and_no_longer_when_it_goes() {
    let repo = repo();
    assert!(!refused(&repo));
    repo.write("src/lib.rs", "const S: &str = include_str!(\"../data.txt\");\n");
    assert!(refused(&repo), "a changed source is read again");
    repo.write("src/lib.rs", "fn f() {}\n");
    assert!(!refused(&repo));
    repo.write("src/new.rs", "const S: &str = include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/data.txt\"));\n");
    assert!(refused(&repo), "a source git does not track counts");
    repo.write(".gitignore", "target/\nsrc/new.rs\n");
    assert!(!refused(&repo), "an ignored source does not");
}

/// Another program may hold a file so that no one else can open it.
#[cfg(windows)]
#[test]
fn a_source_that_cannot_be_read_refuses_the_commit_and_is_read_by_the_next() {
    use std::os::windows::fs::OpenOptionsExt;
    let repo = repo();
    repo.write("src/lib.rs", "const S: &str = include_str!(\"../data.txt\");\n");
    let said = || {
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(repo.dir.path("repo/src/lib.rs")).expect("held");
        let call = repo.event("PreToolUse", "S1", "commit", "git commit -m \"x KIT-T1 [commit-foreign: test]\" -- data.txt");
        let said = CHECK.run(&call).expect("the check runs").refusal.unwrap_or_default();
        drop(held);
        said
    };
    let few = said();
    assert!(few.contains("src/lib.rs") && few.contains("Run the commit again"), "{few}");
    assert!(refused(&repo), "it was not kept as a source that embeds nothing");
    std::fs::remove_dir_all(repo.dir.path("cache")).expect("the list goes");
    many_sources(&repo);
    let many = said();
    assert!(many.contains("src/lib.rs") && many.contains("Run the commit again"), "searched by git: {many}");
}

#[test]
fn a_source_that_stayed_the_same_is_not_read_again() {
    let repo = repo();
    assert!(!refused(&repo));
    let (file, mut value) = kept(&repo);
    value["src/lib.rs"]["v"] = serde_json::json!([[false, "../data.txt", null]]);
    std::fs::write(&file, value.to_string()).expect("writable");
    assert!(refused(&repo), "the kept answer is the one used");
}

#[test]
fn the_list_is_kept_with_this_users_state_and_never_where_another_can_plant_one() {
    let mut repo = repo();
    repo.env.remove("CLAUDE_KIT_CACHE_DIR");
    repo.env.set("CLAUDE_KIT_TURN_STATE", &repo.dir.path("state"));
    repo.env.set("TEMP", &repo.dir.path("temp"));
    repo.env.set("TMPDIR", &repo.dir.path("temp"));
    repo.write("src/lib.rs", "const S: &str = include_str!(\"../data.txt\");\n");
    assert!(refused(&repo));
    assert_eq!(std::fs::read_dir(repo.dir.path("state/claude-kit-embeds")).expect("the folder is there").count(), 1);
    assert!(!std::path::Path::new(&repo.dir.path("temp/claude-kit-embeds")).exists());
    // With no folder of its own the check reads the sources and judges the same.
    for name in ["HOME", "USERPROFILE", "CLAUDE_KIT_TURN_STATE"] {
        repo.env.set(name, &repo.dir.path("repo/src/lib.rs"));
    }
    assert!(refused(&repo));
}
