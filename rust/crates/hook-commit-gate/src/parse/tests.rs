use std::cell::RefCell;

use kit_base::exec::GitOutcome;
use kit_base::Env;
use kit_shell::hits::git_calls::commit_call;

use super::{commit_spec, from_root, kept_revision, message_file, pathspec_files, same_command_adds, Spec};

fn spec(command: &str) -> Spec {
    commit_spec(&commit_call(command, "bash", "", &Env::default()).expect("a commit"))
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
fn a_commit_takes_its_pathspec_all_the_index_or_the_tree() {
    assert_eq!(spec("git commit -m x -- a.rs"), Spec::Paths(vec!["a.rs".into()]));
    assert_eq!(spec("git commit -am x"), Spec::All);
    assert_eq!(spec("git commit -m x"), Spec::Staged);
    assert_eq!(spec("git commit -F msg.txt a.rs"), Spec::Paths(vec!["a.rs".into()]));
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
