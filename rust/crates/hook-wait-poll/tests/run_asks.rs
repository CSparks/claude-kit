//! `builds --result` on a run that has not ended: an agent asks once (KIT-T2393).

use hook_core::testing::{TempDir, TestCall};
use hook_wait_poll::CHECK;
use serde_json::{json, Value};

fn repo() -> TempDir {
    let repo = TempDir::new("run-asks");
    repo.write(".ai/config.yml", "ids:\n  key: \"T\"\n");
    repo.write("state/.keep", "");
    // Enough of a repository for the hook to take this folder as its root.
    for (file, text) in [(".git/HEAD", "ref: refs/heads/main\n"), (".git/objects/.keep", ""), (".git/refs/.keep", "")] {
        repo.write(file, text);
    }
    repo.write("target/broker/runs/run-1-a.json", &record("running"));
    repo
}

fn record(status: &str) -> String {
    json!({ "id": "run-1-a", "status": status }).to_string()
}

/// The refusal for one `builds --result` call, `agent` empty for the main thread.
fn ask(repo: &TempDir, agent: &str) -> Option<String> {
    ask_with(repo, agent, "builds")
}

/// `ask` with the command `builds` is called by.
fn ask_with(repo: &TempDir, agent: &str, builds: &str) -> Option<String> {
    send(repo, agent, &format!("{builds} --result run-1-a"))
}

fn send(repo: &TempDir, agent: &str, command: &str) -> Option<String> {
    let mut payload: Value = json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Bash",
        "tool_input": { "command": command }, "cwd": repo.path("") });
    if !agent.is_empty() {
        payload["agent_id"] = agent.into();
    }
    let call = TestCall::new(payload).cwd(&repo.path("")).env("CLAUDE_KIT_TURN_STATE", &repo.path("state")).build();
    hook_core::judged(CHECK, &call).expect("judged").refusal
}

#[test]
fn a_second_ask_on_a_running_run_is_refused_in_one_line() {
    let repo = repo();
    assert_eq!(ask(&repo, "a1"), None);
    let refusal = ask(&repo, "a1").expect("refused");
    assert_eq!(refusal.trim().lines().count(), 1, "{refusal}");
    assert!(refusal.contains("run-1-a") && refusal.contains("orchestrator resumes you"), "{refusal}");
    assert_eq!(ask(&repo, "a2"), None, "each agent has its own ask");
    assert!(ask_with(&repo, "a2", "kit builds").is_some(), "one ask, however the command is called");
}

/// A handoff names the command for the coordinator (KIT-T2664).
#[test]
fn text_that_names_the_command_is_no_ask() {
    let repo = repo();
    assert_eq!(ask(&repo, "a1"), None, "the ask is spent");
    let said = "Handoff: it still runs, read it with builds --result run-1-a when it ends";
    for command in [
        format!("t notes X-T1 \"{said}\""),
        format!("t notes X-T1 '{said}'"),
        format!("cd /d/x && t notes X-T1 \"{said}\" && git status --short"),
        format!("t notes X-T1 \"first line\n{said}\nit's the last\""),
        format!("t notes X-T1 \"$(cat <<'EOF'\n{said}\nit's the last\nEOF\n)\""),
        format!("cat > note.md <<'EOF'\n{said}\nEOF"),
        format!("git commit -m \"{said}\""),
    ] {
        assert_eq!(send(&repo, "a1", &command), None, "{command}");
    }
}

#[test]
fn an_ask_a_shell_runs_is_counted_however_it_is_written() {
    let missed: Vec<_> = [
        "builds --result run-1-a",
        "cd /d/x && builds --result run-1-a 2>&1 | tail -5",
        "export A='b c'; builds.cmd --result run-1-a",
        "bash -c \"cd /d/x; builds --result run-1-a\"",
        "bash <<'EOF'\nbuilds --result run-1-a\nEOF",
        "t notes X-T1 \"$(builds --result run-1-a)\"",
        "echo \"$(date): $(builds --result run-1-a)\"",
        "bash -c \"$(cat <<'EOF'\nbuilds --result run-1-a # it's run\nEOF\n)\"",
        "echo \"$(cat <<'EOF'\nbuilds --result run-1-a # it's run\nEOF\n)\" | bash",
        "echo 'cd x; builds --result run-1-a' | timeout 9 /usr/bin/bash",
        "t notes X-T1 \"$(cat <<'EOF'\nit's text\nEOF\n)\"; builds --result run-1-a",
        "t notes X-T1 \"$(cat <<'EOF'\nit's text\nEOF\nbuilds --result run-1-a)\"",
        "echo \"$(date): `cd x; builds --result run-1-a`\"",
        "eval \"cd x; builds --result run-1-a\"",
        "sh -c 'cd x; builds --result run-1-a'",
        "bash <<< \"cd x; builds --result run-1-a\"",
        "watch -n 9 'cd x; builds --result run-1-a'",
        "powershell -Command \"cd x; builds --result run-1-a\"",
        "cmd /c \"cd x & builds --result run-1-a\"",
        "cat > target/a.sh <<'EOF'\nbuilds --result run-1-a\nEOF\nbash target/a.sh",
        "ask='cd x; builds --result run-1-a'; eval $ask",
        "if true; then builds --result run-1-a; fi",
        "timeout 100 builds --result run-1-a",
    ]
    .iter()
    .filter(|command| {
        let repo = repo();
        assert_eq!(ask(&repo, "a1"), None);
        send(&repo, "a1", command).is_none()
    })
    .collect();
    assert!(missed.is_empty(), "{missed:#?}");
}

#[test]
fn an_ask_after_the_end_always_answers() {
    let repo = repo();
    assert_eq!(ask(&repo, "a1"), None);
    repo.write("target/broker/runs/run-1-a.json", &record("ended"));
    assert_eq!(ask(&repo, "a1"), None);
    assert_eq!(ask(&repo, "a1"), None);
}

#[test]
fn the_main_thread_is_not_counted() {
    let repo = repo();
    assert_eq!(ask(&repo, ""), None);
    assert_eq!(ask(&repo, ""), None);
}
