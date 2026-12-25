//! The cases of hooks/upstream-gate.test.mjs and upstream-gate-pre-push.test.mjs, run through the JavaScript and the
//! port on the same throwaway repos. Each case names the status it expects, so agreement on a pass proves nothing by
//! accident. No command here is run.

use hook_parity::{Pair, Side};
use hook_upstream_gate::CHECK;
use serde_json::{json, Value};

const YES: &str = "[upstream-policy-read: CONTRIBUTING.md; ai-allowed: yes]";
const NO: &str = "[upstream-policy-read: CONTRIBUTING.md; ai-allowed: no]";
const BEVY: &str = "https://github.com/bevyengine/bevy.git";
const WHO: [&str; 4] = ["-c", "user.name=t", "-c", "user.email=t@t"];

fn git(side: &Side, args: &[&str]) {
    let mut all = WHO.to_vec();
    all.extend(["-c", "protocol.file.allow=always"]);
    all.extend_from_slice(args);
    side.git(&all);
}

fn commit(side: &Side, dir: &str, file: &str, message: &str) {
    side.write(&format!("{dir}/{file}"), "x\n");
    let at = format!("../{dir}");
    git(side, &["-C", &at, "add", "--", file]);
    git(side, &["-C", &at, "commit", "-q", "-m", message]);
}

fn fork(side: &Side) {
    commit(side, "repo", "f.txt", "seed");
    git(side, &["remote", "add", "origin", "https://github.com/CSparks/bevy.git"]);
    git(side, &["remote", "add", "upstream", BEVY]);
    git(side, &["update-ref", "refs/remotes/upstream/main", "HEAD"]);
    git(side, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
}

fn payload(side: &Side, command: &str) -> Value {
    json!({ "session_id": "parity", "cwd": side.repo, "hook_event_name": "PreToolUse", "tool_name": "Bash",
        "tool_input": { "command": command.replace("{repo}", &side.repo.replace('\\', "/")) } })
}

/// A pair whose commits carry one date on both sides, so the hashes a block names are alike.
fn dated(seed: impl Fn(&Side)) -> Pair {
    let mut pair = Pair::new(|_| {});
    for side in &mut pair.sides {
        side.env.set("GIT_AUTHOR_DATE", "2026-06-15T12:00:00Z");
        side.env.set("GIT_COMMITTER_DATE", "2026-06-15T12:00:00Z");
        seed(side);
    }
    pair
}

/// Each `(command, status the JavaScript gives)` compared in one pair of fixtures.
fn compare(pair: &Pair, cases: &[(&str, i32)]) {
    let mut failed = Vec::new();
    for &(command, status) in cases {
        let report = pair.compare(CHECK, |side| payload(side, command));
        if let Err(why) = &report.verdict {
            failed.push(format!("{command}: {why}"));
        } else if report.javascript.status != status {
            failed.push(format!("{command}: the JavaScript gave {} where {status} was expected\n{}", report.javascript.status, report.javascript.stderr));
        }
    }
    assert!(failed.is_empty(), "{} failing case(s):\n{}", failed.len(), failed.join("\n"));
}

#[test]
fn submissions_are_judged_as_the_hook_judges_them() {
    let pair = Pair::new(fork);
    let token_yes = format!("gh pr create --repo bevyengine/bevy --title t  # {YES}");
    let ai_text = format!("gh pr create --repo bevyengine/bevy --body \"Generated with Claude Code\"  # {NO}");
    compare(
        &pair,
        &[
            ("gh pr create --repo bevyengine/bevy --title t --body b", 2),
            ("gh issue create -R bevyengine/bevy -t t", 2),
            ("gh pr comment https://github.com/bevyengine/bevy/pull/26045 -b hi", 2),
            ("gh issue comment 5 -Rbevyengine/bevy -b hi", 2),
            ("GH_REPO=bevyengine/bevy gh pr create --title t", 2),
            ("gh pr create --title t --body b", 2),
            (&token_yes, 0),
            (&ai_text, 2),
            ("gh pr create --repo bevyengine/bevy [upstream-policy-read: ; ai-allowed: yes]", 2),
            ("git push upstream main", 2),
            ("git push -o ci.skip -u upstream main", 2),
            ("git push https://github.com/bevyengine/bevy.git HEAD:main", 2),
            ("git -C \"{repo}\" push upstream main", 2),
            ("bash -c 'git push upstream main'", 2),
            ("echo \\\" ; git push upstream main ; echo \\\"", 2),
            ("t notes KIT-T1 \"moved with git mv, then push it; the \\\"before\\\" form had a gh pr create\"", 0),
            ("echo \"git push upstream main\"", 0),
            ("git push origin main", 0),
            ("git push", 0),
            ("gh pr view 5 --repo bevyengine/bevy", 0),
            ("git commit -m \"gh pr create --repo bevyengine/bevy\"", 0),
            ("gh pr create --repo CSparks/other --title t", 0),
            ("gh pr create --repo bevyengine/bevy --title t  # claude-kit-ignore upstream-policy", 0),
            ("ls -la", 0),
        ],
    );
}

#[test]
fn a_trailered_commit_and_an_exclusion_are_read_as_the_hook_reads_them() {
    let pair = dated(|side| {
        fork(side);
        commit(side, "repo", "g.txt","fix a thing\n\nCo-Authored-By: Claude <noreply@anthropic.com>");
    });
    let no = format!("gh pr create --repo bevyengine/bevy --title t  # {NO}");
    let push = format!("git push upstream main  # {NO}");
    let yes = format!("gh pr create --repo bevyengine/bevy --title t  # {YES}");
    // The branch tracks nothing, so only the remote of the pushed URL's repo tells which commits would be published.
    let url = format!("git push https://github.com/bevyengine/bevy.git HEAD:fix  # {NO}");
    compare(&pair, &[(&no, 2), (&push, 2), (&url, 2), (&yes, 0)]);

    let excluded = Pair::new(|side| {
        fork(side);
        side.write("repo/.claude-kit-ignore.yaml", "upstream-policy:\n  - bevyengine/bevy\n");
    });
    compare(&excluded, &[("gh pr create --repo bevyengine/bevy --title t", 0), ("gh pr create --repo someoneelse/lib --title t", 2)]);
}

fn gated(side: &Side, hook_dir: &str) {
    side.write(&format!("repo/{hook_dir}/pre-push"), "#!/bin/sh\nexit 0\n");
    git(side, &["add", "--", hook_dir]);
    git(side, &["commit", "-q", "-m", "seed"]);
}

#[test]
fn pre_push_wiring_is_judged_as_the_hook_judges_it() {
    let pair = Pair::new(|side| gated(side, ".githooks"));
    compare(&pair, &[("git push origin main", 2), ("git push", 2), ("git -C \"{repo}\" push", 2), ("git status", 0)]);

    let wired = Pair::new(|side| {
        gated(side, ".githooks");
        git(side, &["config", "core.hooksPath", ".githooks"]);
    });
    compare(&wired, &[("git push", 0)]);

    let odd = Pair::new(|side| gated(side, "my hooks"));
    compare(&odd, &[("git push", 2)]);
    let unconventional = Pair::new(|side| gated(side, "hooks"));
    compare(&unconventional, &[("git push", 0)]);
}

/// The fixture repo with `lib` as a submodule whose remote is the folder it was added from.
fn superproject(side: &Side) {
    side.git(&["init", "-q", "-b", "main", "../lib"]);
    commit(side, "lib", "a.txt", "one");
    commit(side, "repo", "f.txt", "seed");
    git(side, &["submodule", "--quiet", "add", "../lib", "lib"]);
    git(side, &["commit", "-q", "-m", "pin"]);
}

#[test]
fn submodule_pointers_are_judged_as_the_hook_judges_them() {
    let clean = Pair::new(superproject);
    compare(&clean, &[("git push", 0)]);

    let unpushed = dated(|side| {
        superproject(side);
        commit(side, "repo/lib", "b.txt", "two");
        git(side, &["add", "--", "lib"]);
        git(side, &["commit", "-q", "-m", "pin two"]);
    });
    compare(&unpushed, &[("git push", 2)]);

    let drifted = dated(|side| {
        superproject(side);
        commit(side, "repo/lib", "b.txt", "two");
    });
    compare(&drifted, &[("git push", 2), ("git push  # claude-kit-ignore push-drift", 0)]);
}
