//! The commit readers over a throwaway repository with a remote, compared with the JavaScript.

mod common;

use common::Temp;
use hook_reply_rules::landed_commits::{self as landed, Commit, Window};
use hook_reply_rules::{announced_landings, receipt_lines, reflog};
use kit_base::{exec, Env};
use serde_json::{json, Value};

fn git(env: &Env, dir: &str, args: &[&str]) {
    let done = exec::git_try(args, dir, env);
    assert!(done.ok, "git {args:?}: {}", done.out);
}

fn commit(env: &Env, temp: &Temp, file: &str, message: &str) {
    let root = temp.path("work");
    temp.write(&format!("work/{file}"), message);
    git(env, &root, &["add", "-A"]);
    git(env, &root, &["commit", "-q", "-m", message]);
}

fn repository(env: &Env, temp: &Temp) -> String {
    let (root, remote) = (temp.path("work"), temp.path("remote.git"));
    git(env, &temp.0, &["init", "-q", "--bare", &remote]);
    git(env, &temp.0, &["init", "-q", "-b", "main", &root]);
    git(env, &root, &["config", "user.email", "dev@example.com"]);
    git(env, &root, &["config", "user.name", "Dev"]);
    git(env, &root, &["remote", "add", "origin", &remote]);
    commit(env, temp, "src/a.rs", "first piece of code");
    commit(env, temp, "notes.md", "docs only, no ticket");
    commit(env, temp, ".ai/SESSION.md", "session note (KIT-T1, KIT-D2, KIT-T1)");
    git(env, &root, &["push", "-q", "origin", "main"]);
    commit(env, temp, "tool.mjs", &format!("unpushed {}", "very long subject ".repeat(8)));
    // Two submodule entries, one of them checked out.
    temp.write("work/lib/kit/.git", "gitdir: elsewhere\n");
    temp.write("work/.gitmodules", "[submodule \"kit\"]\n\tpath = lib/kit\n[submodule \"gone\"]\n\tpath = lib/gone\n");
    root
}

fn record(c: &Commit) -> Value {
    json!({ "sha": c.sha, "shortSha": c.short_sha, "subject": c.subject, "authorEmail": c.author_email, "committedMs": c.committed_ms, "ids": c.ids })
}

#[test]
fn commits_are_listed_and_placed_as_the_javascript_does() {
    let temp = Temp::new();
    let env = Env::from_process();
    let since = kit_base::Clock::system().now_ms - 60_000;
    let root = repository(&env, &temp);
    let theirs = common::oracle("git.mjs", &[&root, &since.to_string()], &[]);

    let window = Window { since_ms: since, skew_ms: landed::TURN_SKEW_MS, ..Window::default() };
    let listed = landed::commits_since(&root, &window, &env);
    let shas = |list: &[Commit]| list.iter().map(|c| c.sha.clone()).collect::<Vec<_>>();
    let mut made: Vec<String> = reflog::made_since(&root, since - landed::TURN_SKEW_MS).expect("a reflog").into_keys().collect();
    made.sort();
    let turn = landed::landed_this_turn(&root, since, &env);
    let authored = Window { since_ms: since, author: "other@example.com", ..Window::default() };
    let later = Window { since_ms: since + 3_600_000, ..Window::default() };
    let mine = json!({
        "commits": listed.iter().map(record).collect::<Vec<_>>(),
        "authored": shas(&landed::commits_since(&root, &authored, &env)),
        "none": landed::commits_since(&root, &later, &env).iter().map(record).collect::<Vec<_>>(),
        "made": made,
        "turn": shas(&turn),
        "touches": listed.iter().map(Commit::touches_project_files).collect::<Vec<_>>(),
        "lines": listed.iter().map(|c| receipt_lines::commit_line(&root, c, &env)).collect::<Vec<_>>(),
        "pushed": landed::is_pushed(&root, &env),
        "submodules": landed::submodules_of(&root),
    });
    common::same(&mine, &theirs);
    assert_eq!(listed.len(), 4);
    assert_eq!(turn.len(), 3, "the uncited docs commit is no landing");

    let named = format!("Landed {} earlier.", listed[0].short_sha);
    assert_eq!(announced_landings::named_in_reply(turn.clone(), &named).len(), 1);
    let transcript = temp.write(
        "t.jsonl",
        &[&named, "the reply being judged"]
            .iter()
            .map(|text| format!("{}\n", json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": text }] } })))
            .collect::<String>(),
    );
    assert_eq!(announced_landings::unannounced_in(&transcript, turn.clone()).len(), 2);
    assert_eq!(announced_landings::unannounced_in(&temp.path("none"), turn).len(), 3);
}

/// Every hook that asks of the landed commits shares two git calls, and none is started again before a ref moves.
#[test]
fn a_commit_is_asked_about_once() {
    let temp = Temp::new();
    let process = Env::from_process();
    let since = kit_base::Clock::system().now_ms - 60_000;
    let root = repository(&process, &temp);
    let event = || {
        let env = process.for_event();
        let landed = landed::landed_this_turn(&root, since, &env);
        let told: Vec<String> = landed.iter().map(|c| receipt_lines::commit_line(&root, c, &env)).collect();
        assert!(landed::newest(&root, &env).is_some_and(|all| all[0].sha == landed[0].sha && all[0].message.starts_with("unpushed very")));
        let waiting = landed::newest_unpushed(&root, &env).expect("git answers").len();
        ((landed.len(), waiting, landed::is_pushed(&root, &env), told[0].ends_with("| pushed")), env.starts() + env.shared_starts())
    };
    assert_eq!([event(), event()], [((3, 1, false, false), 2), ((3, 1, false, false), 0)]);
    git(&process, &root, &["push", "-q", "origin", "main"]);
    assert_eq!([event(), event()], [((3, 0, true, true), 1), ((3, 0, true, true), 0)]);
}

/// The list pieced together from the last answer is the list git gives anew, whatever moved HEAD.
#[test]
fn only_new_commits_are_read_and_the_list_stays_gits_own() {
    let temp = Temp::new();
    let process = Env::from_process();
    let root = repository(&process, &temp);
    let mut asked = 0;
    let mut starts_when = |what: &str| {
        // Another spelling of the folder has no last answer.
        asked += 1;
        let anew = landed::newest(&format!("{root}{}", "/".repeat(asked)), &process.for_event()).expect("git answers");
        let env = process.for_event();
        assert_eq!(landed::newest(&root, &env).expect("git answers"), anew, "{what}");
        env.shared_starts()
    };
    assert_eq!(starts_when("the first question"), 1);
    let run = |args: &[&str]| git(&process, &root, args);
    run(&["push", "-q", "origin", "main"]);
    assert_eq!(starts_when("a push"), 0, "HEAD stands where it stood");
    commit(&process, &temp, "src/b.rs", "one more\n\nwith a body");
    commit(&process, &temp, "src/c.rs", "and another");
    assert_eq!(starts_when("two commits"), 1);
    run(&["commit", "-q", "--amend", "-m", "one more, reworded"]);
    assert_eq!(starts_when("an amend"), 2, "what is no line on top of the last answer is read whole");
    run(&["checkout", "-q", "-b", "side", "HEAD~3"]);
    commit(&process, &temp, "src/side.rs", "beside");
    starts_when("a branch behind");
    run(&["checkout", "-q", "main"]);
    run(&["merge", "-q", "--no-ff", "-m", "both", "side"]);
    starts_when("a merge");
    run(&["reset", "-q", "--hard", "HEAD~3"]);
    starts_when("a reset");
}

#[test]
fn a_turn_that_committed_nothing_starts_no_git() {
    let temp = Temp::new();
    let process = Env::from_process();
    let root = repository(&process, &temp);
    let env = process.for_event();
    let later = kit_base::Clock::system().now_ms + 3_600_000;
    assert!(landed::landed_this_turn(&root, later, &env).is_empty());
    assert_eq!(env.starts() + env.shared_starts(), 0);
}

#[test]
fn a_git_read_that_fails_claims_nothing_pushed() {
    let temp = Temp::new();
    let env = Env::from_process();
    let root = repository(&env, &temp);
    git(&env, &root, &["push", "-q", "origin", "main"]);
    let head = exec::git(&["-C", &root, "rev-parse", "HEAD"], &root, &env).trim().to_string();
    assert_eq!(landed::commit_state(&root, &head, &env), landed::PUSHED);
    assert!(landed::is_pushed(&root, &env));

    // A branch naming a commit the repository does not hold makes the listing of unpushed commits fail.
    let ghost = "0123456789012345678901234567890123456789";
    temp.write("work/.git/refs/heads/broken", &format!("{ghost}\n"));
    let theirs = common::oracle("git-faults.mjs", &[&root, ghost], &[]);
    assert_eq!(theirs, json!({ "commitState": landed::PUSHED, "isPushed": true }), "the JavaScript fault is still there");
    assert_eq!(landed::commit_state(&root, ghost, &env), landed::NOT_PUSHED);
    assert!(!landed::is_pushed(&root, &env));

    let listed: Value = serde_json::from_str(include_str!("differences.json")).expect("a JSON list");
    let functions: Vec<&str> = listed.as_array().expect("a list").iter().filter_map(|d| d["function"].as_str()).collect();
    assert_eq!(functions, ["commitState", "isPushed"]);
}
