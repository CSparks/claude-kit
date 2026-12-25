use kit_base::Env;

use super::{commits, Spec, Typed};

fn all(command: &str) -> Vec<Typed> {
    commits(command, "bash", "", &Env::default())
}

fn spec(command: &str) -> Spec {
    all(command).remove(0).spec
}

fn paths(named: &[&str]) -> Spec {
    Spec::Paths(named.iter().map(ToString::to_string).collect())
}

#[test]
fn a_commit_takes_its_pathspec_all_the_index_or_the_tree() {
    assert_eq!(spec("git commit -m x -- a.rs"), paths(&["a.rs"]));
    assert_eq!(spec("git commit -am x"), Spec::All);
    assert_eq!(spec("git commit -m x"), Spec::Staged);
    assert_eq!(spec("git commit -F msg.txt a.rs"), paths(&["a.rs"]));
    assert_eq!(spec("git commit -m\"add it\" -- a.rs"), paths(&["a.rs"]), "the letters of a joined value are no flags");
    assert_eq!(spec("git commit -m x -- -i"), paths(&["-i"]));
    assert_eq!(spec("git commit -m x -- a.rs \\\n  b.rs"), paths(&["a.rs", "b.rs"]));
}

#[test]
fn a_value_is_read_from_every_assignment_of_its_name() {
    assert_eq!(spec("P=a.rs; P=b.rs; git commit -m x -- $P"), paths(&["a.rs", "b.rs"]));
    assert_eq!(spec("P=a.rs; P+=\" b.rs\"; git commit -m x -- $P"), paths(&["a.rs", " b.rs", "b.rs"]));
    assert_eq!(spec("D=x; git commit -m x -- \"${D}/a.rs\""), paths(&["x/a.rs"]));
    for unknown in ["P=a.rs; P=$(ls); git commit -m x -- $P", "P=`ls`; git commit -m x -- $P", "P=$Q; git commit -m x -- $P", "P=; git commit -m x -- $P"] {
        assert_eq!(spec(unknown), Spec::Untold, "{unknown}");
    }
}

#[test]
fn a_brace_names_each_of_its_choices() {
    assert_eq!(spec("git commit -m x -- {a,b}/{c,d}.rs"), paths(&["a/c.rs", "a/d.rs", "b/c.rs", "b/d.rs"]));
    assert_eq!(spec("C=x; git commit -m x -- $C/{a,b}.rs"), paths(&["x/a.rs", "x/b.rs"]));
    for unknown in ["{1..3}.rs", "{a,{b,c}}.rs"] {
        assert_eq!(spec(&format!("git commit -m x -- {unknown}")), Spec::Untold, "{unknown}");
    }
}

#[test]
fn a_command_substitution_is_one_word() {
    assert_eq!(spec("git commit -m x -- $(git diff --name-only)"), Spec::Untold);
    assert_eq!(spec("git commit -m x -- a.rs `git diff --name-only`"), Spec::Untold);
    assert_eq!(spec("git commit -m $(cat the message) -- a.rs"), paths(&["a.rs"]));
    assert_eq!(spec("(git commit -m x -- a.rs)"), paths(&["a.rs"]));
    assert_eq!(spec("(git commit -m x -- \"a b.rs\")"), paths(&["a b.rs"]));
    assert_eq!(spec("P=a.rs; (cd . && git commit -m x -- \"${P}\")"), paths(&["a.rs"]));
}

#[test]
fn each_commit_has_its_own_folder_and_words() {
    let found = all("cd a && git commit -m one; F=two.txt; cd b && git commit -F $F");
    let words: Vec<String> = found.iter().map(|commit| commit.words.join(" ")).collect();
    assert_eq!(words, ["-m one", "-F two.txt"]);
    assert_ne!(found[0].dir, found[1].dir);
    assert_eq!(all("git commit -m x || git commit -m x").len(), 1);
    assert_eq!(all("T=$(mktemp -d); cd $T; git commit -m x; git commit -am y").len(), 1, "a folder the line does not name");
}
