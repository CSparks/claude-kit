//! What a stop costs in a session with many framework files still changed since they landed: the number of programs does
//! not grow with the files, and the second stop asks git nothing it was already told.

use hook_core::testing::{TempDir, TestCall};
use hook_framework_drift_stop::CHECK;
use serde_json::json;

const FILES: usize = 12;
/// The status, the local commits and the history of one checkout.
const STARTS: u32 = 3;
/// The status alone, while no commit and no branch is new.
const STARTS_AGAIN: u32 = 1;

fn git(dir: &str, args: &[&str]) {
    let all = [&["-C", dir, "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"], args].concat();
    let done = std::process::Command::new("git").args(all).output().unwrap();
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

struct World {
    temp: TempDir,
    framework: String,
}

fn world(name: &str) -> World {
    let temp = TempDir::new(name);
    temp.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    temp.write("rapid-game/seed.rs", "\n");
    git(&temp.path("repo"), &["init", "-q", "-b", "main"]);
    let framework = temp.path("rapid-game").replace('\\', "/");
    git(&framework, &["init", "-q", "-b", "main"]);
    git(&framework, &["add", "."]);
    git(&framework, &["commit", "-q", "-m", "seed"]);
    temp.write("registry.json", &json!({ "projects": { "rapid-game": framework }, "excluded": [] }).to_string());
    World { temp, framework }
}

/// The framework as a submodule of the project: its `.git` is a file, and its refs are under the project's.
fn submodule_world(name: &str) -> World {
    let World { temp, framework: upstream } = world(name);
    let game = temp.path("repo").replace('\\', "/");
    git(&game, &["-c", "protocol.file.allow=always", "submodule", "add", "-q", &upstream, "rapid-game"]);
    git(&game, &["add", "."]);
    git(&game, &["commit", "-q", "-m", "pin"]);
    temp.write("registry.json", &json!({ "projects": { "game": game }, "excluded": [] }).to_string());
    let framework = format!("{game}/rapid-game");
    assert!(std::path::Path::new(&format!("{framework}/.git")).is_file());
    assert!(std::path::Path::new(&format!("{game}/.git/modules/rapid-game/refs")).is_dir());
    World { temp, framework }
}

impl World {
    fn file(&self, at: usize) -> String {
        format!("{}/src/f{at}.rs", self.framework)
    }

    fn write_all(&self, text: &str) {
        for at in 0..FILES {
            let file = std::path::PathBuf::from(self.file(at));
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
    }

    /// The session wrote `text` to every file.
    fn transcript(&self, text: &str) {
        let row = |at| {
            let input = json!({ "file_path": self.file(at), "content": text });
            format!("{}\n", json!({ "type": "assistant", "timestamp": "2026-06-15T09:00:00.000Z", "message": { "content": [{ "type": "tool_use", "name": "Write", "input": input }] } }))
        };
        self.temp.write("t.jsonl", &(0..FILES).map(row).collect::<String>());
    }

    fn stop(&self) -> (bool, u32) {
        let payload = json!({ "hook_event_name": "Stop", "session_id": "cost", "cwd": self.temp.path("repo"), "transcript_path": self.temp.path("t.jsonl") });
        let call = TestCall::new(payload)
            .cwd(&self.temp.path("repo"))
            .kit_root(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
            .env("PATH", &std::env::var("PATH").unwrap_or_default())
            .env("CLAUDE_KIT_REGISTRY", &self.temp.path("registry.json"))
            .env("CLAUDE_KIT_TURN_STATE", &self.temp.path("state"))
            .build();
        let answer = CHECK.run(&call).expect("a verdict");
        (answer.is_refusal(), u32::try_from(call.env.starts()).unwrap())
    }
}

#[test]
fn files_that_landed_and_changed_again_cost_the_same_few_programs() {
    let world = world("drift-cost-landed");
    world.write_all("fn a() { 2 }\n");
    git(&world.framework, &["add", "."]);
    git(&world.framework, &["commit", "-q", "-m", "work"]);
    git(&world.framework, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    world.write_all("fn a() { 9 }\n");
    world.transcript("fn a() { 2 }\n");
    let (held, starts) = world.stop();
    assert!(!held && starts > STARTS, "the session's own text is on the framework's main: {starts} programs");
    let (held, starts) = world.stop();
    assert!(!held && starts == STARTS_AGAIN, "{starts} programs for {FILES} files");
}

#[test]
fn a_ref_that_moves_between_two_stops_is_seen_at_the_second() {
    let world = world("drift-cost-moved");
    let at = &world.framework;
    git(at, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    world.write_all("fn a() { 2 }\n");
    git(at, &["add", "."]);
    git(at, &["commit", "-q", "-m", "work"]);
    world.transcript("fn a() { 2 }\n");
    assert!(world.stop().0, "the commit is not on the framework's main");
    git(at, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    world.write_all("fn a() { 9 }\n");
    let (held, starts) = world.stop();
    assert!(!held, "the commit reached the framework's main: {starts} programs");
    world.transcript("fn a() { 9 }\n");
    git(at, &["commit", "-q", "-am", "more"]);
    let (held, starts) = world.stop();
    assert!(held, "a new local commit waits: {starts} programs");
}

#[test]
fn a_submodule_s_kept_answers_fall_with_its_head_its_branches_its_remote_refs_and_its_config() {
    let world = submodule_world("drift-cost-submodule");
    let at = &world.framework;
    world.write_all("fn a() { 2 }\n");
    world.transcript("fn a() { 2 }\n");
    assert_eq!(world.stop(), (true, STARTS), "the first stop");
    assert_eq!(world.stop().1, STARTS_AGAIN, "nothing moved");
    let changes: [(&str, &[&str]); 4] = [
        ("a branch", &["branch", "side"]),
        ("HEAD", &["checkout", "-q", "--detach"]),
        ("the config", &["config", "branch.side.description", "x"]),
        ("a remote ref", &["update-ref", "refs/remotes/origin/other", "HEAD"]),
    ];
    for (what, change) in changes {
        git(at, change);
        assert_eq!(world.stop().1, STARTS, "{what} changed");
        assert_eq!(world.stop().1, STARTS_AGAIN, "{what} stayed");
    }

    git(at, &["add", "."]);
    git(at, &["commit", "-q", "-m", "work"]);
    assert!(world.stop().0, "the new commit is not on the framework's main");
    git(at, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    world.write_all("fn a() { 9 }\n");
    assert!(!world.stop().0, "the commit reached the framework's main");
}

#[test]
fn a_file_whose_text_never_landed_still_holds() {
    let world = world("drift-cost-held");
    git(&world.framework, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    world.write_all("fn a() { 2 }\n");
    world.transcript("fn a() { 2 }\n");
    let (held, starts) = world.stop();
    assert!(held && starts == STARTS, "{starts} programs for {FILES} files");
}

/// A generator or a later edit rewrites the line before the commit, so the written text is on no commit: once the file
/// reached main and the line is gone, what another writer left uncommitted in it is not this session's.
#[test]
fn a_line_rewritten_before_its_commit_leaves_others_changes_to_their_writer() {
    let world = world("drift-cost-rewritten");
    let at = &world.framework;
    let row = |text: &str| {
        world.write_all(text);
        git(at, &["add", "."]);
        git(at, &["commit", "-q", "-m", "work"]);
        git(at, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    };
    row("a\nb\n");
    row("a\nrow, short\nb\n");
    world.transcript("a\nrow, long\nb\n");
    world.write_all("a\nrow, short\n");
    let (held, starts) = world.stop();
    assert!(!held, "only another writer's removal is uncommitted: {starts} programs");
    world.write_all("a\nrow, long\n");
    let (held, starts) = world.stop();
    assert!(held, "the written row still waits in the working file: {starts} programs");
}

#[test]
fn a_local_commit_whose_patch_is_on_main_under_another_id_holds_nothing() {
    let world = world("drift-cost-patch");
    let at = &world.framework;
    world.write_all("fn a() { 2 }\n");
    git(at, &["add", "."]);
    git(at, &["commit", "-q", "-m", "work"]);
    git(at, &["checkout", "-q", "-b", "up", "HEAD~1"]);
    git(at, &["cherry-pick", "main"]);
    git(at, &["commit", "-q", "--amend", "-m", "pushed from objects"]);
    git(at, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(at, &["checkout", "-q", "main"]);
    git(at, &["branch", "-q", "-D", "up"]);
    world.transcript("fn a() { 2 }\n");
    let (held, starts) = world.stop();
    assert!(!held, "the commit's patch is on the framework's main: {starts} programs");
}

/// A conflict settled in the merge commit itself is the commit that carries the text.
#[test]
fn a_text_that_landed_in_a_merge_is_found() {
    let world = world("drift-cost-merge");
    let at = &world.framework;
    let commit = |text: &str| {
        world.write_all(text);
        git(at, &["add", "."]);
        git(at, &["commit", "-q", "-m", "work"]);
    };
    commit("base\n");
    git(at, &["checkout", "-q", "-b", "side"]);
    commit("side\n");
    git(at, &["checkout", "-q", "main"]);
    commit("main\n");
    git(at, &["merge", "-q", "-s", "ours", "--no-commit", "side"]);
    commit("settled\n");
    git(at, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    world.write_all("later\n");
    world.transcript("settled\n");
    let (held, starts) = world.stop();
    assert!(!held && starts > STARTS, "{starts} programs");
}
