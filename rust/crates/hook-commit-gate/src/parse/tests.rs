use std::cell::RefCell;

use kit_base::exec::GitOutcome;
use kit_base::Env;

use super::{from_root, kept_revision, message_file, pathspec_files, plain_commit_paths, same_command_adds};

#[test]
fn only_one_commit_of_listed_options_and_bare_relative_paths_is_plain() {
    let paths = |command: &'static str| plain_commit_paths(command, "bash");
    assert_eq!(paths("git commit -q -F \"C:/tmp/msg.txt\" -- src/a.mjs src/b.mjs"), Some(vec!["src/a.mjs", "src/b.mjs"]));
    assert_eq!(paths("git commit --quiet --message 'a (b); $c' -- a\n"), Some(vec!["a"]));
    assert_eq!(paths("git commit -m \"two\n\nlines -- here\" --file msg -- a"), Some(vec!["a"]));
    assert_eq!(paths("cd /d/dev/kit && git commit -q -m x -- a"), Some(vec!["a"]));
    assert_eq!(paths("cd \"C:/my kit/sub\" && git commit -m x -- a b"), Some(vec!["a", "b"]));
    assert_eq!(paths("git -C D:/dev/kit commit -m x -- a"), Some(vec!["a"]));
    assert_eq!(paths("git commit -m x -- a 2>&1"), Some(vec!["a"]));
    assert_eq!(paths("cd kit && git -C sub commit -m x -- a 2>&1 | grep -v 'LF will' | cut -c1-90 | tail -22"), Some(vec!["a"]));
    for command in [
        "cd $D && git commit -m x -- a",
        "cd - && git commit -m x -- a",
        "cd \"$(git commit -m y)\" && git commit -m x -- a",
        "cd sub; git commit -m x -- a",
        "cd sub || git commit -m x -- a",
        "cd a && cd b && git commit -m x -- a",
        "git -C $D commit -m x -- a",
        "git -C a -C b commit -m x -- a",
        "git -c core.x=y commit -m x -- a",
        "git --git-dir=x commit -m x -- a",
        "git commit -m x -- a | sh",
        "git commit -m x -- a | tee out.rs",
        "git commit -m x -- a | tail -1 > out.rs",
        "git commit -m x -- a > out.rs",
        "git commit -m x -- a 2>&1 | tail -1 && git commit -m y",
        "git commit -m x -- a | tail -1; git commit -m y",
        "git commit -m x -- a | grep \"$(git commit -m y)\"",
        "git commit -m x -- a | tail -1\ngit commit -m y",
        "git commit -m x a",
        "git commit --inc -m x -- a",
        "git commit --al -m x -- a",
        "git commit -i -m x -- a",
        "git commit -am x -- a",
        "git commit -mx -- a",
        "git commit --message=x -- a",
        "git commit -m x -- \"a\"",
        "git commit -m x -- /d/repo",
        "git commit -m x -- D:/repo",
        "git commit -m x -- .",
        "git commit -m x -- src/../a",
        "git commit -m x -- src/*.mjs",
        "git commit -m x -- :!a",
        "git commit -m x -- $F",
        "git commit -m x -- a'b'",
        "git commit -m \"$(git commit -m y)\" -- a",
        "git commit -m x -- a && git commit -m y",
        "git commit -m x -- a\ngit commit -m y",
        "git add b && git commit -m x -- a",
        "(git commit -m y -- a)",
    ] {
        assert_eq!(plain_commit_paths(command, "bash"), None, "{command}");
    }
    assert_eq!(plain_commit_paths("git commit -m x -- a", "powershell"), None);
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
