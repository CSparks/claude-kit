//! A commit is warned of the changed sources a push refuses for having no covering test (KIT-T2419).

use hook_commit_gate::CHECK;
use tree_changes::testing::Repo;

const WARNING: &str = "no covering test";

/// A crate below the root whose map covers one of its two sources, both changed and staged.
fn repo() -> Repo {
    let repo = Repo::new();
    for (file, text) in [
        ("crates/c/Cargo.toml", "[package]\nname = \"c\"\n"),
        ("crates/c/test-map.json", "{\"covers\":{\"src/held.rs\":[\"tests/t.rs\"],\"src/helped.rs\":[\"tests/common/mod.rs\"]}}"),
        ("crates/c/tests/t.rs", ""),
        ("crates/c/src/lib.rs", "mod held;\nmod helped;\nmod bare;\n"),
        ("crates/c/src/held.rs", "fn a() {}\n"),
        ("crates/c/src/helped.rs", "fn a() {}\n"),
        ("crates/c/src/bare.rs", "fn a() {}\n"),
        ("crates/c/src/bare_tests.rs", "fn a() {}\n"),
    ] {
        repo.write(file, text);
    }
    repo.commit();
    for file in ["lib", "held", "helped", "bare", "bare_tests"] {
        let path = format!("crates/c/src/{file}.rs");
        let before = std::fs::read_to_string(repo.dir.path(&format!("repo/{path}"))).expect("the source");
        repo.write(&path, &format!("{before}fn b() {{}}\n"));
    }
    repo.git(&["add", "-A"]);
    repo
}

fn notes(repo: &Repo, message: &str) -> String {
    let command = format!("git commit -m \"{message}\"");
    let answer = CHECK.run(&repo.event("PreToolUse", "S1", "commit", &command)).expect("answered");
    assert_eq!(answer.refusal, None);
    answer.notes
}

#[test]
fn a_changed_source_no_test_target_covers_is_named_and_the_commit_passes() {
    let said = notes(&repo(), "change KIT-T1");
    assert!(said.contains(WARNING), "{said}");
    for named in ["crates/c/src/bare.rs", "crates/c/src/helped.rs"] {
        assert!(said.contains(named), "{said}");
    }
    for spared in ["src/held.rs", "src/lib.rs", "bare_tests.rs"] {
        assert!(!said.contains(spared), "{said}");
    }
}

#[test]
fn a_message_that_says_no_test_is_needed_is_not_warned() {
    let said = notes(&repo(), "change KIT-T1 [no-test: renames only]");
    assert!(!said.contains(WARNING), "{said}");
}
