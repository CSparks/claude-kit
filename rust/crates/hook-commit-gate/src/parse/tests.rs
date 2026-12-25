use kit_base::Env;
use kit_shell::hits::git_calls::commit_call;

use super::{commit_spec, kept_revision, message_file, same_command_adds, Spec};

fn spec(command: &str) -> Spec {
    commit_spec(&commit_call(command, "bash", "", &Env::default()).expect("a commit"))
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
}

#[test]
fn an_add_in_the_same_command_names_what_the_commit_carries() {
    assert_eq!(same_command_adds("git add -- a.rs b/c.rs && git commit -m x", "bash"), ["a.rs", "b/c.rs"]);
    assert_eq!(same_command_adds("git add -A && git commit -m x", "bash"), ["."]);
    assert_eq!(same_command_adds("git -C sub stage x.rs", "bash"), ["x.rs"]);
    assert_eq!(same_command_adds("F=a.rs; git add $F", "bash"), ["a.rs"]);
    assert_eq!(same_command_adds("git add `ls`", "bash"), ["."]);
    assert_eq!(same_command_adds("(git add x.rs)", "bash"), ["x.rs"]);
    assert!(same_command_adds("git status && echo add", "bash").is_empty());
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
