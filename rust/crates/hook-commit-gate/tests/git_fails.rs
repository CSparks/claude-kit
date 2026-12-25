//! A commit while one git call fails or hangs. This program also stands in for git: a copy of it named `git` fails or waits
//! at the call it is told, and runs the real one for every other. A case starts at most 40 programs, each ended by the
//! gate's own limit.

use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use hook_commit_gate::CHECK;
use tree_changes::testing::Repo;

const REAL_GIT: &str = "TEST_REAL_GIT";
const FAILING: &str = "TEST_FAILING";
const HANGS: &str = "TEST_HANGS";
const FAULT: &str = "fatal: the disk is gone";
/// Longer than the gate is given in the case that hangs.
const HANG: Duration = Duration::from_secs(60);
const GIVEN: Duration = Duration::from_secs(12);
const PIN: &str = "1234567890123456789012345678901234567890";
const JUDGED: &str = "change KIT-T1 [commit-foreign: test] 1234567";

fn as_git(real: &str) -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let call = args.join(" ");
    if std::env::var(FAILING).is_ok_and(|part| call.contains(&part)) {
        if std::env::var(HANGS).is_ok() {
            std::thread::sleep(HANG);
        }
        eprintln!("{FAULT}");
        return ExitCode::from(128);
    }
    let code = Command::new(real).args(&args).status().ok().and_then(|ended| ended.code());
    ExitCode::from(code.and_then(|code| u8::try_from(code).ok()).unwrap_or(u8::MAX))
}

/// A crate, a doc tree, and staged: a data file, a doc, a ticket, a new public source and a submodule's pointer.
fn repo() -> Repo {
    let repo = Repo::new();
    for (file, text) in [
        ("Cargo.toml", "[package]\nname = \"c\"\n"),
        ("test-map.json", "{\"covers\":{\"src/lib.rs\":[\"tests/t.rs\"]}}"),
        ("tests/t.rs", ""),
        ("src/lib.rs", "pub fn f() {}\n"),
        ("docs/TREE.md", ""),
        ("README.md", "one\n"),
        ("data.txt", "one\n"),
    ] {
        repo.write(file, text);
    }
    repo.commit();
    repo.write("README.md", "two\n");
    repo.write("data.txt", "two\n");
    repo.write("src/lib.rs", "pub fn f() {}\npub fn g() {}\n");
    repo.git(&["add", "-A"]);
    repo.git(&["update-index", "--add", "--cacheinfo", &format!("160000,{PIN},sub")]);
    repo
}

fn refusal(repo: &Repo, message: &str, given: Duration) -> String {
    let mut call = repo.event("PreToolUse", "S1", "commit", &format!("git commit -m \"{message}\""));
    call.deadline = Instant::now() + given;
    CHECK.run(&call).expect("answered").refusal.unwrap_or_default()
}

/// A file written unjudged, committed unseen and deleted since, while git cannot say what was committed: the next commit
/// that holds the file still judges it.
fn forgets_an_unjudged_write(repo: &mut Repo, failing: &str) -> bool {
    let long = "export const a = 3;\n".repeat(700);
    let file = format!("src/{}.mjs", failing.len());
    let mut call = repo.event("PreToolUse", "S1", "w1", "");
    let mut payload = call.payload.value().clone();
    payload["tool_name"] = "Write".into();
    payload["tool_input"] = serde_json::json!({ "file_path": repo.dir.path(&format!("repo/{file}")), "content": long });
    call.payload = hook_core::Payload::from_value(payload).expect("a payload");
    hook_pre_write::CHECK.at_limit(&call);
    repo.write(&file, &long);
    repo.commit();
    std::fs::remove_file(repo.dir.path(&format!("repo/{file}"))).expect("deleted");
    repo.write("note.txt", failing);
    repo.git(&["add", "--", "note.txt"]);
    repo.env.set(FAILING, failing);
    refusal(repo, JUDGED, Duration::from_secs(100));
    repo.env.set(FAILING, "no call holds this");
    repo.write(&file, &format!("{long}{long}"));
    repo.git(&["add", "--", &file]);
    !refusal(repo, JUDGED, Duration::from_secs(100)).contains("judged now and not passed")
}

fn main() -> ExitCode {
    let me = std::env::current_exe().expect("this program's path");
    if me.file_stem().is_some_and(|name| name == "git") {
        return as_git(&std::env::var(REAL_GIT).expect("the real git"));
    }
    let mut repo = repo();
    let mut unjudged = Repo::new();
    let path = repo.env.get("PATH").expect("a PATH").to_string();
    let name = format!("git{}", std::env::consts::EXE_SUFFIX);
    let real = std::env::split_paths(&path).map(|dir| dir.join(&name)).find(|file| file.is_file()).expect("git on the PATH");
    std::fs::create_dir(repo.dir.path("bin")).expect("a folder");
    std::fs::copy(&me, repo.dir.path(&format!("bin/{name}"))).expect("the stand-in");
    let folders = std::iter::once(repo.dir.path("bin").into()).chain(std::env::split_paths(&path));
    let fake_first = std::env::join_paths(folders).expect("a PATH");
    for repo in [&mut repo, &mut unjudged] {
        repo.env.set("PATH", fake_first.to_str().expect("text"));
        repo.env.set(REAL_GIT, real.to_str().expect("text"));
    }

    let patient = Duration::from_secs(100);
    assert_eq!(refusal(&repo, JUDGED, patient), "", "with a git that answers it passes");
    let mut passed = Vec::new();
    for failing in [
        "core.quotepath=off ls-files -s",
        "ls-files -s -- sub",
        "ls-tree HEAD -- sub",
        "diff --cached -U0",
        "diff --cached --name-status",
        "ls-files --cached --others",
        "show HEAD:README.md",
        "show HEAD:src/lib.rs",
        "show :src/lib.rs",
    ] {
        repo.env.set(FAILING, failing);
        let said = refusal(&repo, JUDGED, patient);
        if !(said.contains(FAULT) && said.contains("Run the commit again")) {
            passed.push(format!("{failing}: {said:?}"));
        }
    }
    for failing in ["diff --name-only --no-renames", "ls-tree --name-only HEAD"] {
        if forgets_an_unjudged_write(&mut unjudged, failing) {
            passed.push(format!("{failing}: the unjudged write is forgotten"));
        }
    }
    repo.env.set(FAILING, "ls-files --cached --others");
    let unasked = refusal(&repo, &format!("{JUDGED} [no-test: text only]"), patient);
    repo.env.set(HANGS, "1");
    let begun = Instant::now();
    let slow = refusal(&repo, JUDGED, GIVEN);
    if !(slow.contains("ls-files --cached --others") && slow.contains("ran past") && begun.elapsed() < GIVEN) {
        passed.push(format!("a git that hangs, after {:?}: {slow:?}", begun.elapsed()));
    }
    assert!(passed.is_empty(), "not refused with git's reason:\n{}", passed.join("\n"));
    assert_eq!(unasked, "", "a commit whose embeds are not judged asks nothing");
    println!("a commit is refused while a git it needs gives no answer ... ok");
    ExitCode::SUCCESS
}
