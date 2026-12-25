//! A commit of a file that Rust source embeds, judged from what each source was last seen to embed. Each test starts
//! at most 60 git calls, all of them waited for.

use hook_commit_gate::CHECK;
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

#[test]
fn a_source_that_stayed_the_same_is_not_read_again() {
    let repo = repo();
    assert!(!refused(&repo));
    let (file, mut value) = kept(&repo);
    value["src/lib.rs"]["v"] = serde_json::json!([[false, "../data.txt", null]]);
    std::fs::write(&file, value.to_string()).expect("writable");
    assert!(refused(&repo), "the kept answer is the one used");
}
