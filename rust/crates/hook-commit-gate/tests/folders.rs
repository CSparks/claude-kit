//! Which repo and which files a commit is judged by: from a subfolder, behind a folder change, and when git gives no
//! answer. Commands are text only and never run.

use hook_commit_gate::CHECK;
use tree_changes::testing::Repo;

/// The refusal, "" when the commit passes.
fn judged(repo: &Repo, command: &str) -> String {
    CHECK.run(&repo.event("PreToolUse", "S1", "commit", command)).expect("the check runs").refusal.unwrap_or_default()
}

/// A repo with committed code under `rust/`, as the kit's own.
fn with_rust_folder() -> Repo {
    let repo = Repo::new();
    repo.write("rust/crates/x/lib.rs", "pub fn a() {}\n");
    repo.write("rust/crates/x/other.rs", "pub fn b() {}\n");
    repo.commit();
    repo
}

#[test]
fn a_commit_from_a_subfolder_is_judged_by_the_files_it_names() {
    let repo = with_rust_folder();
    repo.write("rust/crates/x/lib.rs", "pub fn a() { b() }\n");
    let full = format!("cd '{}' && git commit -m change -- lib.rs", repo.dir.path("repo/rust/crates/x"));
    for command in [
        "cd rust && git commit -m change -- crates/x/lib.rs",
        "cd rust && git add crates/x/lib.rs && git commit -m change",
        "cd rust && git add . && git commit -m change",
        "cd rust/crates && git commit -m change ../crates/x/lib.rs",
        "git -C rust commit -m change -- crates/x/lib.rs",
        "git -C rust add crates/x/lib.rs && git commit -m change",
        "pushd rust && cargo check && popd && git commit -m change -- rust/crates/x/lib.rs",
        &full,
    ] {
        let refused = judged(&repo, command);
        assert!(!refused.is_empty(), "passed unjudged: {command}");
    }
}

#[test]
fn a_fine_commit_from_a_subfolder_passes() {
    let repo = with_rust_folder();
    edit(&repo, "rust/crates/x/lib.rs", "pub fn a() { b() }\n");
    // Work of no known writer beside it is not this commit's.
    repo.write("src/a.mjs", "export const a = 9;\n");
    let typed_whole = format!("git add '{0}' && git commit -m \"change KIT-T1\" -- '{0}'", repo.dir.path("repo/rust/crates/x/lib.rs"));
    for command in [
        typed_whole.as_str(),
        "cd rust && git add crates/x/lib.rs && git commit -m \"change KIT-T1\" -- crates/x/lib.rs",
        "cd rust && git add . && git commit -m \"change KIT-T1\"",
        "cd rust && git add crates/x && git commit -m \"change KIT-T1\"",
        "git -C rust commit -m \"change KIT-T1\" -- crates/x/lib.rs",
        "(cd rust && cargo check) && git commit -m \"change KIT-T1\" -- rust/crates/x/lib.rs",
    ] {
        assert_eq!(judged(&repo, command), "", "{command}");
    }
    // The same commit with the unknown work in it is refused, so the passes above were judged.
    assert!(judged(&repo, "cd rust && git add -A && git commit -m \"change KIT-T1\"").contains("src/a.mjs"));
}

/// What an Edit or Write leaves in the ledgers: this session wrote the file.
fn edit(repo: &Repo, rel: &str, content: &str) {
    for (event, check) in [("PreToolUse", hook_pre_write::CHECK), ("PostToolUse", hook_tool_write_record::CHECK)] {
        let mut call = repo.event(event, "S1", "w1", "");
        let mut payload = call.payload.value().clone();
        payload["tool_name"] = "Write".into();
        payload["tool_input"] = serde_json::json!({ "file_path": repo.dir.path(&format!("repo/{rel}")), "content": content });
        call.payload = hook_core::Payload::from_value(payload).expect("a payload");
        assert_eq!(check.run(&call).expect("the check runs").refusal, None);
        repo.write(rel, content);
    }
}

#[test]
fn a_commit_behind_a_bracketed_folder_change_is_judged_in_its_own_repo() {
    let repo = Repo::new();
    std::fs::create_dir_all(repo.dir.path("repo/rapid-game/.git")).expect("a folder");
    repo.write("src/a.mjs", "export const a = 3;\n");
    repo.git(&["add", "--", "src/a.mjs"]);
    assert!(!judged(&repo, "(cd rapid-game && cargo check) && git commit -m x").is_empty());
    assert!(!judged(&repo, "git -C rapid-game add b.rs; git commit -m x").is_empty());
}

/// The way a refused commit in a new temp folder is told to take.
#[test]
fn a_commit_in_a_folder_written_out_is_judged_by_that_folders_own_repo() {
    let repo = Repo::new();
    repo.write("src/a.mjs", "export const a = 3;\n");
    repo.git(&["add", "--", "src/a.mjs"]);
    let scratch = repo.dir.path("scratch");
    repo.git(&["init", "-q", &scratch]);
    repo.dir.write("scratch/a.rs", "fn main() {}\n");
    let slashed = scratch.replace('\\', "/");
    for command in [
        format!("git -C '{scratch}' commit -m seed"),
        format!("git -C \"{slashed}\" add -A && git -C \"{slashed}\" commit -m seed"),
        format!("cd \"{slashed}\" && git add -A && git commit -m seed"),
    ] {
        assert_eq!(judged(&repo, &command), "", "{command}");
    }
    let refused = judged(&repo, "T=$(mktemp -d); cd \"$T\" && git init -q && git commit -m seed");
    assert!(refused.contains("BLOCKED") && refused.contains("git -C <its full path> commit") && refused.contains("inside a test or a script file"), "{refused}");
    assert!(!judged(&repo, "git commit -m seed").contains("full path"));
}

/// The text of a line does not tell which repo a commit behind a folder it makes lands in. The index moves a submodule
/// pointer no message below names.
#[test]
fn a_commit_in_a_repo_the_line_makes_is_judged_in_the_one_it_started_in() {
    let repo = with_rust_folder();
    let pointer = format!("160000,{},sub", kit_base::exec::git(&["rev-parse", "HEAD"], &repo.root(), &repo.env).trim());
    repo.git(&["update-index", "--add", "--cacheinfo", &pointer]);
    let made = "d=$(mktemp -d) && cd \"$d\" && git init -q . && mkdir -p projects && git add -A && git -c user.name=t commit -qm s";
    let root = repo.root().replace('\\', "/");
    for command in [
        "git commit -m s".to_string(),
        made.to_string(),
        format!("{made} && env -C '{root}' git commit -m t"),
        format!("function cd {{ :; }}; {made}"),
        format!("cd ( ) {{ :; }}; {made}"),
        format!("{made} && c\\d '{root}' && git commit -m t"),
        format!("{made} && 'c'd '{root}' && git \"com\"mit -m t"),
        made.replacen(" && cd", "; cd", 1),
        made.replace(" && git -c", "; git -c"),
        format!("{made}; git commit -m t"),
        format!("{made} && cd \"$OLDPWD\" && git commit -m t"),
        format!("{made} && cd '{root}' && git commit -m t"),
        format!("{made} && git -C '{root}' commit -m t"),
        format!("{made} && bash -c 'cd \"$R\"; git commit -m t'"),
        format!("git commit -m t; {made}"),
    ] {
        assert!(judged(&repo, &command).contains("submodule pointer"), "{command}: {}", judged(&repo, &command));
    }
}

#[test]
fn a_git_that_cannot_answer_refuses_the_commit_and_says_why() {
    let repo = Repo::new();
    repo.write("src/a.mjs", "export const a = 3;\n");
    repo.write(".git/index", "damaged");
    for command in [
        "git commit -m \"change KIT-T1\" -- src/a.mjs",
        "git add src/a.mjs && git commit -m \"change KIT-T1\"",
        "git commit -m \"change KIT-T1\"",
        "git commit -am \"change KIT-T1\"",
    ] {
        let refused = judged(&repo, command);
        assert!(refused.contains("git could not say what this commit holds") && refused.contains("index"), "{command}: {refused}");
    }
}

/// The check starts node once.
#[test]
fn a_crate_list_check_that_ends_early_refuses_the_commit() {
    let repo = Repo::new();
    let registry = repo.env.get("CLAUDE_KIT_REGISTRY").expect("a registry of its own");
    std::fs::write(registry, serde_json::json!({ "trustedScripts": [repo.root()] }).to_string()).expect("writable");
    repo.write("docs/CRATES.md", "");
    repo.write("scripts/crates-md.mjs", "process.exit(0);\n");
    repo.commit();
    repo.write("Cargo.toml", "[package]\nname = \"c\"\n");
    repo.git(&["add", "--", "Cargo.toml"]);
    assert_eq!(judged(&repo, "git commit -m \"change KIT-T1\""), "");
    repo.write("scripts/crates-md.mjs", "process.exit(134);\n");
    let refused = judged(&repo, "git commit -m \"change KIT-T1\"");
    assert!(refused.contains("crates-md.mjs --check` ended with 134") && refused.contains("Run the commit again"), "{refused}");
}

#[test]
fn a_commit_not_judged_in_time_is_refused_and_other_commands_are_not() {
    let repo = Repo::new();
    let late = |command: &str| CHECK.at_limit(&repo.event("PreToolUse", "S1", "commit", command)).refusal;
    assert!(late("git commit -m \"change KIT-T1\"").expect("refused").contains("could not be checked"));
    assert_eq!(late("git log --grep=commit"), None);
    assert_eq!(late("git add src/a.mjs"), None);
    std::fs::remove_dir_all(repo.dir.path("repo/.ai")).expect("the work store goes");
    assert_eq!(late("git commit -m x"), None);
}

/// The advice of the worktree guard's refusal of `git stash`, for a session's own changes.
#[test]
fn what_the_worktree_guard_advises_passes() {
    let repo = Repo::new();
    edit(&repo, "src/a.mjs", "export const a = 3;\n");
    assert_eq!(judged(&repo, "git commit -am \"wip: baseline [no-log: baseline]\""), "");
    assert_ne!(judged(&repo, "git commit -am \"wip: baseline\""), "");
}

/// Git Bash's `/c/...` is how an agent's shell names a patch file.
#[cfg(windows)]
#[test]
fn a_staged_patch_named_as_git_bash_names_it_is_read() {
    let repo = Repo::new();
    repo.write("src/a.mjs", "export const a = 3;\n");
    repo.git(&["add", "--", "src/a.mjs"]);
    let index = kit_base::exec::git(&["diff", "--cached"], &repo.root(), &repo.env);
    let file = repo.dir.write("mine.patch", &index).replace('\\', "/");
    let typed = format!("/{}{}", file[..1].to_lowercase(), &file[2..]);
    assert_eq!(judged(&repo, &format!("git commit -m \"change KIT-T1 [staged-patch: {typed}]\"")), "");
    let missing = judged(&repo, "git commit -m \"change KIT-T1 [staged-patch: //host/share/a.patch]\"");
    assert!(missing.contains("cannot be read"), "{missing}");
}

#[test]
fn the_first_commit_of_a_repo_is_no_failure_of_git() {
    let repo = Repo::bare();
    repo.write(".ai/config.yml", "");
    repo.git(&["add", "-A"]);
    assert!(!judged(&repo, "git commit -am \"first KIT-T1\"").contains("git could not say"));
}
