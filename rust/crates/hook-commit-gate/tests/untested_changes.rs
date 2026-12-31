//! The agent is told with its commit which changed sources a push refuses for having no covering test (KIT-T2419, KIT-T2645).

use hook_commit_gate::CHECK;
use tree_changes::testing::Repo;

const WARNING: &str = "no covering test";
const PUSH_RULE: (&str, &str) = ("scripts/gate/crate-map.mjs", "");

/// A crate in `folder` of a repo with `files`, whose sources are all changed and staged.
fn repo(folder: &str, map: &str, files: &[(&str, &str)]) -> Repo {
    let repo = Repo::new();
    repo.write(&format!("{folder}/Cargo.toml"), "[package]\nname = \"c\"\n");
    files.iter().for_each(|(file, text)| repo.write(file, text));
    if !map.is_empty() {
        repo.write(&format!("{folder}/test-map.json"), map);
    }
    let sources = ["lib", "held", "helped", "bare", "bare_tests"].map(|name| format!("{folder}/src/{name}.rs"));
    sources.iter().for_each(|file| repo.write(file, "fn a() {}\n"));
    repo.write(&format!("{folder}/tests/t.rs"), "use c::held::a;\n");
    repo.commit();
    sources.iter().for_each(|file| repo.write(file, "fn a() {}\nfn b() {}\n"));
    repo.git(&["add", "-A"]);
    repo
}

/// What the agent reads with the commit, which passes.
fn told(repo: &Repo, message: &str) -> String {
    let command = format!("git commit -m \"{message}\"");
    let answer = CHECK.run(&repo.event("PreToolUse", "S1", "commit", &command)).expect("answered");
    assert_eq!(answer.refusal, None);
    answer.context.unwrap_or_default()
}

fn named(told: &str) -> Vec<&str> {
    told.lines().filter_map(|line| line.strip_prefix("  ")).collect()
}

const MAP: &str = r#"{"covers":{"src/held.rs":["tests/t.rs"],"src/helped.rs":["tests/common/mod.rs"],"src/bare.rs":[]}}"#;

#[test]
fn a_changed_source_no_test_target_covers_is_named_and_the_commit_passes() {
    let said = told(&repo("crates/c", MAP, &[]), "change KIT-T1");
    assert!(said.contains(WARNING), "{said}");
    assert_eq!(named(&said), ["crates/c/src/bare.rs", "crates/c/src/helped.rs"]);
}

#[test]
fn a_framework_crate_with_no_map_is_judged_by_the_rule_of_its_push() {
    // `bare` has a test file beside it, `held` is named by one; the glob import of `helped` names no module.
    let said = told(&repo("rust/c", "", &[PUSH_RULE]), "change KIT-T1");
    assert_eq!(named(&said), ["rust/c/src/helped.rs"], "{said}");
    let said = told(&repo("rust/c", r#"{"covers":{},"extra":{"src/helped.rs":["tests/t.rs"]}}"#, &[PUSH_RULE]), "change KIT-T1");
    assert_eq!(said, "", "listed under extra");
    let said = told(&repo("rust/c", MAP, &[PUSH_RULE]), "change KIT-T1");
    assert_eq!(named(&said), ["rust/c/src/bare.rs", "rust/c/src/helped.rs"], "an entry of the map counts before the rule");
}

#[test]
fn a_crate_nothing_judges_is_not_warned_of() {
    assert_eq!(told(&repo("rust/c", "", &[]), "change KIT-T1"), "", "a repo whose push has no such rule");
    assert_eq!(told(&repo("tools/c", "", &[PUSH_RULE]), "change KIT-T1"), "", "a crate the push does not judge");
}

#[test]
fn a_message_that_says_no_test_is_needed_is_not_warned() {
    assert_eq!(told(&repo("crates/c", MAP, &[]), "change KIT-T1 [no-test: renames only]"), "");
}
