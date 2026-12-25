//! The ledger writers answer from the repo's files what git answers, and start nothing to do it.

use std::path::Path;
use std::process::Command;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::frameworks::turn_writes::{record_submodule_activity, record_turn_write, repo_relative, session_write_heads, session_writes};
use kit_store::tool_writes::{clean_writers, hash_of, record_predicted_write};
use kit_store::turn_state::TurnStore;
use serde_json::json;

fn git(dir: &str, args: &[&str]) -> (bool, String) {
    let done = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "protocol.file.allow=always"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git");
    (done.status.success(), String::from_utf8_lossy(&done.stdout).trim().to_string())
}

fn write(path: &str, text: &str) {
    std::fs::create_dir_all(Path::new(path).parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// What git says the file's path in its repo is, empty outside every repo.
fn git_relative(file: &str) -> String {
    let file = Path::new(file);
    let (ok, prefix) = git(file.parent().unwrap().to_str().unwrap(), &["rev-parse", "--show-prefix"]);
    if ok { format!("{prefix}{}", file.file_name().unwrap().to_str().unwrap()) } else { String::new() }
}

struct Fixture {
    base: String,
    turns: TurnStore,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let made = std::env::temp_dir().join(format!("kit-ledger-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&made);
        std::fs::create_dir_all(&made).unwrap();
        let base = jspath::slashed(&jspath::realpath(made.to_str().unwrap()).unwrap());
        let turns = TurnStore { dir: format!("{base}/state"), uid: None, dry_run: false };
        Fixture { base, turns }
    }

    fn repo(&self, name: &str) -> String {
        let repo = format!("{}/{name}", self.base);
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        repo
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

#[test]
fn path_and_head_are_git_s_in_every_kind_of_repo() {
    let fixture = Fixture::new("paths");
    let library = fixture.repo("library");
    write(&format!("{library}/lib.rs"), "x\n");
    git(&library, &["add", "."]);
    git(&library, &["commit", "-qm", "one"]);
    let main = fixture.repo("main");
    write(&format!("{main}/top.rs"), "x\n");
    write(&format!("{main}/sub/deep.rs"), "x\n");
    git(&main, &["add", "."]);
    git(&main, &["submodule", "add", "-q", &library, "vendor/lib"]);
    git(&main, &["commit", "-qm", "one"]);
    let linked = format!("{}/linked", fixture.base);
    git(&main, &["worktree", "add", "-q", "--detach", &linked]);
    let branched = format!("{}/branched", fixture.base);
    git(&main, &["worktree", "add", "-q", "-b", "other", &branched]);
    let unborn = fixture.repo("unborn");
    write(&format!("{unborn}/first.rs"), "x\n");
    write(&format!("{main}/new.rs"), "x\n");
    write(&format!("{}/loose/file.rs", fixture.base), "x\n");

    let cases = [
        (main.clone(), "top.rs"),
        (main.clone(), "sub/deep.rs"),
        (format!("{main}/vendor/lib"), "lib.rs"),
        (linked.clone(), "sub/deep.rs"),
        (main.clone(), "new.rs"),
        (branched, "top.rs"),
        // A detached HEAD.
        (linked, "top.rs"),
        (unborn, "first.rs"),
        (format!("{}/loose", fixture.base), "file.rs"),
    ];
    for (number, (root, rel)) in cases.iter().enumerate() {
        let file = jspath::resolve(Style::native(), root, &[rel]);
        let env = Env::from_process();
        let session = format!("s{number}");
        let expected = git_relative(&file);
        assert_eq!(repo_relative(&file, &env), expected, "{file}");
        assert_eq!(record_turn_write(&fixture.turns, root, &file, &session, 1, &env), expected, "{file}");
        assert_eq!(env.starts(), 0, "{file}");
        if !expected.is_empty() {
            let (ok, head) = git(root, &["rev-parse", "HEAD"]);
            let recorded = session_write_heads(&fixture.turns, root, &session).remove(&expected).unwrap_or_default();
            assert_eq!(recorded, if ok { head } else { String::new() }, "{file}");
        }
    }

    let env = Env::from_process();
    record_submodule_activity(&fixture.turns, &format!("{main}/vendor/lib"), "sm", &env);
    assert_eq!(session_writes(&fixture.turns, &main, "sm"), ["vendor/lib"]);
    // A repo that lies inside another and is not its submodule counts for nothing there.
    let nested = fixture.repo("main/nested");
    record_submodule_activity(&fixture.turns, &nested, "nested", &env);
    assert!(session_writes(&fixture.turns, &main, "nested").is_empty());
    assert_eq!(env.starts(), 0);
}

#[test]
fn the_clean_mark_is_git_s_answer_read_from_files() {
    let fixture = Fixture::new("clean");
    let repo = fixture.repo("repo");
    for name in ["clean.rs", "crlf.rs", "dirty.rs", "staged.rs", "sub/deep.rs"] {
        write(&format!("{repo}/{name}"), "one\n");
    }
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    write(&format!("{repo}/crlf.rs"), "one\r\n");
    git(&repo, &["config", "core.autocrlf", "true"]);
    write(&format!("{repo}/dirty.rs"), "changed by hand\n");
    write(&format!("{repo}/staged.rs"), "staged\n");
    git(&repo, &["add", "staged.rs"]);
    write(&format!("{repo}/new.rs"), "one\n");

    // The file and whether its edit is marked as starting from committed text. Git calls `staged.rs` changed: its
    // staged text is not told from committed text without reading git's objects.
    let cases = [("clean.rs", true), ("crlf.rs", true), ("sub/deep.rs", true), ("dirty.rs", false), ("staged.rs", true), ("new.rs", false)];
    for (name, marked) in cases {
        let file = format!("{repo}/{name}");
        let text = std::fs::read_to_string(&file).unwrap();
        let env = Env::from_process();
        let input = json!({ "old_string": text.trim(), "new_string": "two" });
        record_predicted_write(&fixture.turns, &repo, name, Path::new(&file), &input, "me|", 2, &env);
        let after = hash_of(text.replace(text.trim(), "two").as_bytes());
        assert_eq!(!clean_writers(&fixture.turns, &repo, name, &after).is_empty(), marked, "{name}");
        assert_eq!(env.starts(), 0, "{name}");
        let tracked = git(&repo, &["ls-files", "--error-unmatch", "--", name]).0;
        let as_git = tracked && git(&repo, &["diff", "--quiet", "HEAD", "--", name]).0;
        assert_eq!(as_git, marked && name != "staged.rs", "{name}: git's own answer");
    }
}
