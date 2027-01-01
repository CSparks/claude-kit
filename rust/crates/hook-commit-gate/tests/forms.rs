//! The forms a `git commit` is typed in, each judged by the files it takes. Commands are text only and never run. A test
//! starts at most 200 git calls, all of them waited for.

use hook_commit_gate::CHECK;
use kit_shell::deeper_commands::TOO_DEEP_MESSAGE;
use kit_shell::lead_command_walk::MAX_NESTING;
use kit_store::checkout_holder::{holders_dir, Claim, Holders};
use tree_changes::testing::Repo;

const NAME_THEM: &str = "Name them after `--`";
const NOT_OURS: &str = "were not written by this session";

/// The refusal, "" when the commit passes.
fn judged(repo: &Repo, command: &str) -> String {
    CHECK.run(&repo.event("PreToolUse", "S1", "commit", command)).expect("the check runs").refusal.unwrap_or_default()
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
fn paths_only_the_shell_knows_are_judged_by_everything_the_commit_could_take() {
    let repo = Repo::new();
    edit(&repo, "src/a.mjs", "export const a = 3;\n");
    let forms = [
        "-m \"change KIT-T1\" -- $FILES",
        "-m \"change KIT-T1\" \"$1\"",
        "-m \"change KIT-T1\" -- $(git diff --name-only)",
        "-m \"change KIT-T1\" -- `git diff --name-only`",
        "-m \"change KIT-T1\" -- src/{1..3}.mjs",
        "-m \"change KIT-T1\" -- ~/repo/src",
        "-m \"change KIT-T1\" --pathspec-from-file=list",
        "-m \"change KIT-T1\" --pathspec-from-file list",
    ];
    for form in forms {
        assert_eq!(judged(&repo, &format!("git commit {form}")), "", "all of it is this session's: {form}");
    }
    repo.write("src/theirs.mjs", "export const b = 1;\n");
    for form in forms {
        let refused = judged(&repo, &format!("git commit {form}"));
        assert!(refused.contains(NOT_OURS) && refused.contains("src/theirs.mjs") && refused.contains(NAME_THEM), "{form}: {refused}");
    }
}

/// Below the last level read a commit is refused, and a line that only commits at the top is judged as ever.
#[test]
fn a_commit_is_judged_however_deep_it_stands() {
    let repo = Repo::new();
    edit(&repo, "src/a.mjs", "export const a = 3;\n");
    repo.write("src/theirs.mjs", "export const b = 1;\n");
    for deep in [1, MAX_NESTING, MAX_NESTING + 1, MAX_NESTING * 3] {
        let inside = |command: &str| (1..deep).fold(command.to_string(), |inner, _| format!("echo $({inner})"));
        for commit in ["git commit", "git com\\\nmit"] {
            let refused = judged(&repo, &format!("echo \"$({})\"", inside(&format!("{commit} -m KIT-T1 -- src/theirs.mjs"))));
            assert!(refused.contains(if deep > MAX_NESTING { TOO_DEEP_MESSAGE } else { NOT_OURS }), "{deep} {commit}: {refused}");
        }
        let own = format!("git commit -m \"change KIT-T1 $({})\" -- src/a.mjs", inside("date"));
        assert_eq!(judged(&repo, &own), "", "{own}");
    }
}

#[test]
fn paths_the_command_itself_assigns_are_the_ones_judged() {
    let repo = Repo::new();
    edit(&repo, "src/a.mjs", "export const a = 3;\n");
    edit(&repo, "src/b.mjs", "export const b = 3;\n");
    edit(&repo, "src/$id.mjs", "export const id = 3;\n");
    repo.write("src/theirs.mjs", "export const c = 1;\n");
    for own in [
        "P=src/a.mjs; git commit -m \"change KIT-T1\" -- $P",
        "P=\"src/a.mjs src/b.mjs\"; git add $P && git commit -m \"change KIT-T1\" -- $P",
        "C=src; P=\"$C/a.mjs ${C}/b.mjs\" && git commit -m \"change KIT-T1\" -- $P 2>&1 | tail -1",
        "P=src/a.mjs; P=\"$P src/b.mjs\"; git commit -m \"change KIT-T1\" -- $P",
        "F='src/a.mjs'; cd . && (git commit -m \"change KIT-T1\" -- \"$F\")",
        "git commit -m \"change KIT-T1\" -- src/{a,b}.mjs",
        "git commit -m \"change KIT-T1\" -- 'src/$id.mjs'",
        "git commit -m\"fix KIT-T1\" -- src/a.mjs",
    ] {
        assert_eq!(judged(&repo, own), "", "{own}");
        let uncited = judged(&repo, &own.replace("KIT-T1", ""));
        assert!(uncited.contains("does not touch the plan-of-record"), "{own}: {uncited}");
    }
    for theirs in [
        "P=\"src/a.mjs src/theirs.mjs\"; git commit -m \"change KIT-T1\" -- $P",
        "C=src; git commit -m \"change KIT-T1\" -- $C/a.mjs $C/theirs.mjs",
        "P=src/a.mjs; P=src/theirs.mjs; git commit -m \"change KIT-T1\" -- $P",
        "P=$(cat list); git commit -m \"change KIT-T1\" -- $P",
    ] {
        assert!(judged(&repo, theirs).contains("src/theirs.mjs"), "{theirs}");
    }
}

#[test]
fn every_commit_of_a_command_is_judged() {
    let repo = Repo::new();
    edit(&repo, "src/a.mjs", "export const a = 3;\n");
    repo.write("src/theirs.mjs", "export const c = 1;\n");
    let mine = "git commit -m \"change KIT-T1\" -- src/a.mjs";
    assert_eq!(judged(&repo, &format!("{mine} || {mine}")), "");
    for command in [
        format!("{mine} && git add src/theirs.mjs && git commit -m two -- src/theirs.mjs"),
        format!("{mine}; bash -c 'git commit -m two -- src/theirs.mjs'"),
        format!("git -C {} commit -m elsewhere; git commit -m \"two KIT-T1\" -- src/theirs.mjs", repo.dir.path("").replace('\\', "/")),
    ] {
        let refused = judged(&repo, &command);
        assert!(refused.contains(NOT_OURS) && refused.contains("src/theirs.mjs"), "{command}: {refused}");
    }
}

#[test]
fn a_commit_that_includes_paths_takes_what_is_staged_too() {
    let repo = Repo::new();
    edit(&repo, "src/a.mjs", "export const a = 3;\n");
    repo.write("src/unstaged.mjs", "export const d = 1;\n");
    let forms = ["-i src/a.mjs -m \"change KIT-T1\"", "-qi -m \"change KIT-T1\" src/a.mjs", "--include -m \"change KIT-T1\" -- src/a.mjs"];
    for form in forms {
        assert_eq!(judged(&repo, &format!("git commit {form}")), "", "{form}");
    }
    repo.write("src/staged.mjs", "export const c = 1;\n");
    repo.git(&["add", "--", "src/staged.mjs"]);
    for form in forms {
        let refused = judged(&repo, &format!("git commit {form}"));
        assert!(refused.contains("src/staged.mjs") && !refused.contains("src/unstaged.mjs"), "{form}: {refused}");
    }
    assert_eq!(judged(&repo, "git commit -m \"change KIT-T1\" -- src/a.mjs"), "");
}

#[test]
fn a_file_name_outside_ascii_is_judged_as_it_is_written() {
    let repo = Repo::new();
    edit(&repo, "src/a.mjs", "export const a = 3;\n");
    repo.write("src/größe.mjs", "export const c = 1;\n");
    repo.git(&["add", "--", "src/größe.mjs"]);
    for command in ["git commit -m \"change KIT-T1\"", "git commit -m \"change KIT-T1\" -- src"] {
        let refused = judged(&repo, command);
        assert!(refused.contains("src/größe.mjs"), "{command}: {refused}");
    }
}

#[test]
fn a_claim_that_cannot_be_read_is_not_an_absent_one() {
    let repo = Repo::new();
    edit(&repo, "src/a.mjs", "export const a = 3;\n");
    let commit = "git commit -m \"change KIT-T1\" -- src/a.mjs";
    assert_eq!(judged(&repo, commit), "");
    let holders = Holders { dir: holders_dir(&repo.env) };
    let (root, now_ms) = (repo.root(), kit_base::Clock::system().now_ms);
    holders.claim_file(&Claim { tree: &root, session: "S2", rel: "src/other.mjs", now_ms, ..Claim::default() });
    let claims = std::fs::read_dir(std::path::Path::new(&holders.dir).join("_claims")).expect("claims").flatten().next().expect("a tree").path();
    let theirs = std::fs::read_dir(claims).expect("a folder").flatten().map(|f| f.path()).find(|f| f.to_string_lossy().contains("S2")).expect("theirs");
    std::fs::write(&theirs, "{ \"tree\": ").expect("half of it");
    for command in [commit, "git add src/a.mjs && git commit -m \"change KIT-T1\""] {
        let refused = judged(&repo, command);
        assert!(refused.contains("what other writers hold could not be read") && refused.contains("Run the commit again"), "{command}: {refused}");
    }
    // A writer silent longer than any claim stands is not live, whatever its file holds.
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(24 * 60 * 60);
    std::fs::File::options().write(true).open(&theirs).and_then(|file| file.set_modified(long_ago)).expect("an old file");
    assert_eq!(judged(&repo, commit), "");
}
