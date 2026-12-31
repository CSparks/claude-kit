//! Where the port is stricter or louder than the JavaScript: a move into another repo, a git that fails, a check past
//! its limit, and the reminder of a cleared submission. No command here is run.

use hook_core::{Answer, Call, Check, Event, Runner, Verdict};
use hook_parity::Side;
use hook_upstream_gate::CHECK;
use serde_json::json;

const NO: &str = "[upstream-policy-read: CONTRIBUTING.md; ai-allowed: no]";

/// An own repo at `repo` and beside it a fork checkout `bevy` with the upstream remote.
fn beside() -> Side {
    let side = Side::new("guards");
    side.git(&["init", "-q", "-b", "main", "../bevy"]);
    side.git(&["-C", "../bevy", "remote", "add", "upstream", "https://github.com/bevyengine/bevy.git"]);
    side.git(&["remote", "add", "origin", "https://github.com/CSparks/mine.git"]);
    side
}

fn call(side: &Side, tool: &str, command: &str) -> hook_core::testing::TestCall {
    let payload = json!({ "session_id": "guards", "cwd": side.repo, "hook_event_name": "PreToolUse", "tool_name": tool,
        "tool_input": { "command": command } });
    let mut call = hook_core::testing::TestCall::new(payload).cwd(&side.repo);
    for (name, value) in side.env.iter() {
        call = call.env(name, value);
    }
    call
}

/// The refusal, "" for a pass.
fn refusal(side: &Side, tool: &str, command: &str) -> String {
    call(side, tool, command).run(CHECK).expect("answered").refusal.unwrap_or_default()
}

#[test]
fn a_push_is_judged_in_the_repo_the_line_moves_to() {
    let side = beside();
    for (tool, command) in [
        ("Bash", "(cd ../bevy && git push upstream main)"),
        ("Bash", "cd ../bevy || git push upstream main"),
        ("Bash", "pushd ../bevy && git push upstream main"),
        ("PowerShell", "Set-Location ..\\bevy; git push upstream main"),
    ] {
        let text = refusal(&side, tool, command);
        assert!(text.contains("to bevyengine/bevy"), "{command}: {text}");
    }
    assert_eq!(refusal(&side, "Bash", "(cd ../bevy && git status) && git push origin main"), "");
}

#[test]
fn a_push_is_judged_by_the_address_git_would_push_to() {
    let side = beside();
    let stranger = "https://github.com/stranger/fork.git";
    side.git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
    side.git(&["remote", "add", "upstream", "https://github.com/bevyengine/bevy.git"]);
    side.git(&["remote", "add", "other", "https://github.com/CSparks/other.git"]);
    side.git(&["remote", "set-url", "--push", "other", stranger]);
    side.git(&["remote", "add", "mirror", "https://github.com/bevyengine/bevy.git"]);
    side.git(&["remote", "set-url", "--push", "mirror", "https://github.com/CSparks/bevy.git"]);
    let refused_for = |command: &str, slug: &str| {
        let text = refusal(&side, "Bash", command);
        assert!(text.contains(&format!("to {slug},")), "{command}: {text}");
    };
    refused_for("git push --signed upstream main", "bevyengine/bevy");
    refused_for("git push --repo=https://github.com/stranger/fork.git", "stranger/fork");
    refused_for("git push --repo https://github.com/stranger/fork.git", "stranger/fork");
    refused_for("git push other main", "stranger/fork");
    assert_eq!(refusal(&side, "Bash", "git push mirror main"), "");
    assert_eq!(refusal(&side, "Bash", "git push --repo=upstream origin main"), "");
    for key in ["branch.main.pushRemote", "branch.main.remote", "remote.pushDefault"] {
        side.git(&["config", key, stranger]);
        refused_for("git push", "stranger/fork");
        side.git(&["config", "--unset", key]);
    }
    // The branch's own push setting comes before the general one, that before its fetch setting; the last value counts.
    side.git(&["config", "remote.pushDefault", "origin"]);
    side.git(&["config", "branch.main.remote", stranger]);
    assert_eq!(refusal(&side, "Bash", "git push"), "");
    side.git(&["config", "branch.main.pushRemote", "origin"]);
    side.git(&["config", "--add", "branch.main.pushRemote", stranger]);
    refused_for("git push", "stranger/fork");
}

#[test]
fn a_git_that_fails_refuses_the_submission() {
    let side = beside();
    side.write("repo/.git/config", "[remote\n");
    for command in ["git push upstream main", "gh pr create --repo bevyengine/bevy --title t"] {
        let text = call(&side, "Bash", command).run(CHECK).expect("answered").refusal.unwrap_or_default();
        assert!(text.contains("could not be checked") && text.contains("git remote -v failed"), "{command}: {text}");
    }
}

/// The own repo with `sub` checked out inside it and recorded as a submodule pointer.
fn with_submodule() -> Side {
    let side = beside();
    side.git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
    side.git(&["init", "-q", "-b", "main", "sub"]);
    side.write("repo/sub/a.txt", "a\n");
    side.git(&["-C", "sub", "add", "a.txt"]);
    let commit = |dir: &str| side.git(&["-C", dir, "-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-q", "-m", "c"]);
    commit("sub");
    side.git(&["add", "sub"]);
    commit(".");
    side
}

#[test]
fn a_submodule_read_that_fails_refuses_the_push() {
    for (file, text, failed) in [
        ("repo/.git/refs/heads/main", "1111111111111111111111111111111111111111\n", "git ls-tree HEAD -- sub failed"),
        ("repo/sub/.git/config", "[remote\n", "git rev-parse HEAD failed"),
    ] {
        let side = with_submodule();
        assert_eq!(refusal(&side, "Bash", "git push origin main"), "");
        side.write(file, text);
        let answer = refusal(&side, "Bash", "git push origin main");
        assert!(answer.contains("could not be checked") && answer.contains(failed), "{file}: {answer}");
    }
}

#[test]
fn past_the_limit_a_submission_is_refused_and_nothing_else() {
    let side = beside();
    let at_limit = |command: &str| {
        CHECK.at_limit(&call(&side, "Bash", command).build()).is_refusal()
    };
    assert!(at_limit("git push upstream main") && at_limit("cd x && gh pr create --title t"));
    assert!(!at_limit("ls -la") && !at_limit("git commit -m \"then push it\""));
}

/// A check under the name of a wired hook: the gate with a judgement that crashes, or another hook that passes.
struct StandIn {
    name: &'static str,
    crashes: bool,
}

impl Check for StandIn {
    fn name(&self) -> &'static str {
        self.name
    }

    fn check_id(&self) -> &'static str {
        self.name
    }

    fn run(&self, _call: &Call) -> Verdict {
        assert!(!self.crashes, "the judgement crashes");
        Ok(Answer::pass())
    }

    fn at_limit(&self, call: &Call) -> Answer {
        if self.crashes { CHECK.at_limit(call) } else { Answer::pass() }
    }
}

#[test]
fn a_crash_of_the_check_refuses_a_submission_and_nothing_else() {
    let side = beside();
    let mut checks: Vec<&'static dyn Check> = Vec::new();
    for name in Runner::new(Vec::new()).unported(Event::PreToolUse, "Bash") {
        checks.push(Box::leak(Box::new(StandIn { name, crashes: name == CHECK.name() })));
    }
    assert!(checks.iter().any(|check| check.name() == CHECK.name()), "the gate is wired to the event");
    let runner = Runner::new(checks);
    let answer = |command: &str| runner.answer(&call(&side, "Bash", command).build()).expect("answered").outcome;
    let refused = answer("git push origin main");
    assert_eq!(refused.status, 2, "{}", refused.stderr);
    assert!(refused.stderr.contains("could not be checked") && refused.stderr.contains("Run it again"), "{}", refused.stderr);
    assert_eq!(answer("ls -la").status, 0);
}

#[test]
fn a_cleared_submission_reminds_the_agent() {
    let side = beside();
    let command = format!("gh issue create --repo bevyengine/bevy -t t  # {NO}");
    let answer = call(&side, "Bash", &command).run(CHECK).expect("answered");
    assert_eq!(answer.refusal, None);
    assert!(answer.context.as_deref().is_some_and(|c| c.contains("the maintainer's own words")), "{answer:?}");
}
