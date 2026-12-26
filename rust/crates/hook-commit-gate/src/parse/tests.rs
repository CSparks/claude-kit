use std::cell::RefCell;

use kit_base::exec::GitOutcome;
use kit_base::Env;

use super::{from_root, is_plain_path_commit, kept_revision, message_file, pathspec_files, same_command_adds};

#[test]
fn only_one_commit_of_literal_paths_is_plain() {
    let plain = |command: &str, path: &str| is_plain_path_commit(command, "bash", &[path.to_string()]);
    assert!(plain("git commit -q -F msg.txt -- src/a.mjs", "src/a.mjs"));
    assert!(plain("git commit -m \"a (b); c\" -- src", "src"));
    for path in ["src/*.mjs", ":!src/a.mjs", ":(glob)src/a", ".", "src/../a", "src/", "src/{a,b}"] {
        assert!(!plain("git commit -m x -- p", path), "{path}");
    }
    for command in [
        "git commit -m x src/a.mjs",
        "git add b && git commit -m x -- src/a.mjs",
        "(git commit -m y -- src/a.mjs)",
        "bash -c \"git commit -m y -- src/a.mjs\"",
        "git commit -m \"$(git commit -m y)\" -- src/a.mjs",
        "git -C sub commit -m x -- src/a.mjs",
    ] {
        assert!(!plain(command, "src/a.mjs"), "{command}");
    }
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
}

const ROOT: &str = if cfg!(windows) { "C:\\r" } else { "/r" };

/// What the adds name, from the root, in a command started there.
fn adds(command: &str) -> Vec<String> {
    let env = Env::default();
    same_command_adds(command, "bash", ROOT, &env).iter().map(|add| from_root(ROOT, &add.dir, &add.path, &env)).collect()
}

#[test]
fn an_add_in_the_same_command_names_what_the_commit_carries() {
    assert_eq!(adds("git add -- a.rs b/c.rs && git commit -m x"), ["a.rs", "b/c.rs"]);
    assert_eq!(adds("git add -A && git commit -m x"), ["."]);
    assert_eq!(adds("git -C sub stage x.rs"), ["sub/x.rs"]);
    assert_eq!(adds("git -C sub add -A"), ["."]);
    assert_eq!(adds("git -C sub add . ../b.rs"), ["sub", "b.rs"]);
    assert_eq!(adds("git add ."), ["."]);
    assert_eq!(adds("F=a.rs; git add $F"), ["a.rs"]);
    assert_eq!(adds("git add `ls`"), ["."]);
    assert_eq!(adds("(git add x.rs)"), ["x.rs"]);
    assert_eq!(adds("bash -c 'git add x.rs'"), ["x.rs"]);
    assert_eq!(adds("git --new-option add x.rs"), ["."]);
    assert!(adds("git status && echo add").is_empty());
}

#[test]
fn a_status_git_fails_at_is_asked_for_by_folder_before_the_reason_is_given() {
    let paths = ["src".to_string()];
    let asked = RefCell::new(Vec::new());
    let fails = |times: usize| {
        asked.borrow_mut().clear();
        pathspec_files(&paths, &|args| {
            asked.borrow_mut().push(args.join(" "));
            let ok = asked.borrow().len() > times;
            GitOutcome { ok, out: if ok { " M src/a.rs\n?? src/new/\n" } else { "fatal: no memory" }.to_string() }
        })
    };
    let listed = || Ok(vec!["src/a.rs".to_string(), "src/new/".to_string()]);
    assert_eq!(fails(0), listed());
    assert_eq!(*asked.borrow(), ["status --porcelain -uall -- src"]);
    assert_eq!(fails(1), listed());
    assert_eq!(*asked.borrow(), ["status --porcelain -uall -- src", "status --porcelain -- src"]);
    assert_eq!(fails(2), Err("fatal: no memory".to_string()));
}

#[test]
fn the_message_file_and_the_kept_commit_are_read_from_the_words() {
    assert_eq!(message_file(&words("-F msg.txt")), Some(Some("msg.txt".into())));
    assert_eq!(message_file(&words("-aFmsg.txt")), Some(Some("msg.txt".into())));
    assert_eq!(message_file(&words("--file=-")), Some(None));
    assert_eq!(message_file(&words("-m x")), None);
    assert_eq!(kept_revision(&words("--amend")), Some("HEAD".into()));
    assert_eq!(kept_revision(&words("-C abc123")), Some("abc123".into()));
    assert_eq!(kept_revision(&words("--amend -m x")), None);
}
