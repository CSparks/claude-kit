//! The port against hooks/branch-guard.mjs, and what its ordinary path costs.

use hook_branch_guard::CHECK;
use hook_core::testing::{TempDir, TestCall};
use hook_core::{Answer, Budget};
use hook_parity::{ready_cases, seeded_pair, Pair, Side};
use serde_json::json;

const WHO: [&str; 6] = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];

/// An adopted repo with a second local branch, a branch only its remote has and a remote URL.
fn seed(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    side.write("repo/a.txt", "a\n");
    side.git(&["add", "-A"]);
    side.git(&[&WHO[..], &["commit", "-q", "-m", "start"]].concat());
    side.git(&["branch", "side-line"]);
    side.git(&["remote", "add", "origin", "https://example.test/owner/kit.git"]);
    side.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    side.git(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]);
}

#[test]
fn the_shell_cases_answer_as_the_hook_does() {
    let mut pair = seeded_pair();
    // The launcher's refused marker is filed under each side's own repo path, so both states stay outside the fixtures.
    let states = [TempDir::new("state-js"), TempDir::new("state-rs")];
    for (side, state) in pair.sides.iter_mut().zip(&states) {
        side.env.set("CLAUDE_KIT_TURN_STATE", &state.path(""));
    }
    let mut refused = 0;
    for (number, case) in ready_cases().iter().enumerate() {
        let report = pair.compare(CHECK, |side| case.payload(number + 1, "PreToolUse", side));
        report.assert_passes();
        refused += usize::from(report.javascript.status == 2);
    }
    assert!(refused > 0, "the hook refuses some ready case");
}

#[test]
fn a_move_off_main_is_refused_as_the_hook_refuses_it() {
    let cases = [
        ("git switch side-line", 2),
        ("git checkout side-line", 2),
        ("git checkout -b new", 2),
        ("git branch new", 2),
        ("git worktree add ../w", 2),
        ("git checkout main", 0),
        ("git checkout -- a.txt", 0),
        ("git branch -d side-line", 0),
        ("echo git branch new", 0),
        ("git branch new # [maintainer-asked-branch: make one]", 0),
        ("git clone https://example.test/owner/kit.git ../again", 2),
        ("git clone https://example.test/other/thing.git ../thing", 0),
        ("git clone . ../copy", 2),
    ];
    let pair = Pair::new(seed);
    for (command, status) in cases {
        let report = pair.compare(CHECK, |side| {
            json!({
                "hook_event_name": "PreToolUse", "session_id": "S1", "cwd": side.repo, "tool_name": "Bash",
                "tool_input": { "command": command },
            })
        });
        assert_eq!(report.javascript.status, status, "{command}: {}", report.javascript.stderr);
        report.assert_passes();
    }
}

/// `git checkout <name>` creates a local branch from a remote one: the port refuses it and the hook does not.
#[test]
fn a_checkout_of_a_remote_only_branch_is_refused_where_the_hook_passes_it() {
    let pair = Pair::new(seed);
    for side in &pair.sides {
        side.git(&["update-ref", "refs/remotes/origin/theirs", "HEAD"]);
    }
    let report = pair.compare(CHECK, |side| {
        json!({
            "hook_event_name": "PreToolUse", "session_id": "S1", "cwd": side.repo, "tool_name": "Bash",
            "tool_input": { "command": "git checkout theirs" },
        })
    });
    assert_eq!((report.javascript.status, report.rust.status), (0, 2));
}

/// From a folder that is no project, as `D:/dev` is. The hook judges these in the folder the session is in.
#[test]
fn a_command_is_judged_in_the_folder_it_runs_in() {
    let pair = Pair::new(seed);
    let side = &pair.sides[1];
    let outside = TempDir::new("branch-guard-outside");
    let judged = |tool: &str, cwd: &str, command: &str| {
        let payload = json!({ "hook_event_name": "PreToolUse", "session_id": "S1", "tool_name": tool, "tool_input": { "command": command } });
        let mut call = TestCall::new(payload).cwd(cwd).build();
        call.env = side.env.for_event();
        CHECK.run(&call).expect("runs").refusal
    };
    let (repo, away) = (side.repo.as_str(), outside.path(""));
    for (tool, command) in [
        ("Bash", format!("(cd '{repo}' && git checkout -b x)")),
        ("Bash", format!("pushd '{repo}' && git switch -c x && popd")),
        ("Bash", format!("cd '{away}'; cd '{repo}'; git worktree add ../w")),
        ("PowerShell", format!("Set-Location '{repo}'; git checkout -b x")),
    ] {
        assert!(judged(tool, &away, &command).is_some(), "passed: {command}");
    }
    assert!(judged("Bash", repo, &format!("(cd '{away}' && ls) && git checkout -b x")).is_some());
    for command in [format!("(cd '{away}' && git checkout -b x)"), format!("cd '{away}' && git clone //host/share/r.git //host/share/copy")] {
        assert_eq!(judged("Bash", repo, &command), None, "{command}");
    }
}

#[test]
fn a_branch_only_a_remote_has_is_refused_without_starting_git() {
    let dir = TempDir::new("branch-guard");
    dir.write(".ai/config.yml", "");
    dir.write(".git/HEAD", "ref: refs/heads/main\n");
    dir.write(".git/config", "[core]\n\tbare = false\n");
    dir.write(".git/objects/info/none", "");
    dir.write(".git/refs/remotes/origin/theirs", "0000000000000000000000000000000000000000\n");
    let run = |command: &str| {
        let call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } }))
            .cwd(&dir.path(""));
        call.assert_within(CHECK, Budget::ORDINARY).expect("runs")
    };
    assert!(run("git checkout theirs").refusal.is_some());
    for command in ["ls -la", "git status", "cargo build", "git log --oneline"] {
        assert_eq!(run(command), Answer::pass(), "{command}");
    }
}
