//! A shell command proven to only read runs, with one line naming the preferred tool (KIT-D239).

use hook_core::testing::{TempDir, TestCall};
use hook_core::Answer;
use hook_query_gate::CHECK;
use serde_json::{json, Value};

struct Gate {
    temp: TempDir,
}

impl Gate {
    fn new(name: &str) -> Gate {
        Gate { temp: TempDir::new(name) }
    }

    fn ask(&self, tool: &str, input: Value, agent: &str) -> Answer {
        // This crate's folder: inside an adopted repository.
        let repo = env!("CARGO_MANIFEST_DIR");
        let call = TestCall::new(json!({
            "hook_event_name": "PreToolUse", "tool_name": tool, "session_id": "S1", "agent_id": agent, "cwd": repo,
            "tool_input": input,
        }))
        .cwd(repo)
        .env("CLAUDE_KIT_SEARCH_LOG_DIR", &self.temp.path("log"))
        .env("CLAUDE_KIT_TURN_STATE", &self.temp.path("state"))
        .kit_root("/k");
        call.run(CHECK).expect("never a fault")
    }

    fn bash(&self, command: &str, agent: &str) -> Answer {
        self.ask("Bash", json!({ "command": command }), agent)
    }

    fn log(&self) -> String {
        let files = std::fs::read_dir(self.temp.path("log")).into_iter().flatten().flatten();
        files.map(|file| std::fs::read_to_string(file.path()).unwrap_or_default()).collect()
    }
}

#[track_caller]
fn noted(answer: Answer, command: &str) {
    assert!(!answer.is_refusal(), "refused: {command}: {answer:?}");
    let note = answer.context.unwrap_or_else(|| panic!("no note: {command}"));
    assert!(note.starts_with("Ran as asked") && !note.contains('\n'), "{note}");
}

#[test]
fn a_command_that_only_reads_runs_with_one_line() {
    let gate = Gate::new("read-note-runs");
    let reads = [
        "tail -n 5 src/gate.rs",
        "grep -rn fn src",
        "cat .ai/tickets/a.md .ai/tickets/b.md",
        "grep -n \"a \\\" b\" src/gate.rs",
        "sed -n '1,20p' src/gate.rs",
        "git log --oneline | head -3; head -n 5 src/judge.rs; git branch --show-current",
        "grep -c fn src/*.rs",
        "tail -n 3 src/gate.rs 2>/dev/null",
    ];
    for (at, command) in reads.iter().enumerate() {
        noted(gate.bash(command, &format!("a{at}")), command);
    }
}

/// The reader of a substitution reads the pipe; the path past its closing paren belongs to the command around it (KIT-T2551).
#[test]
fn a_filter_on_a_pipe_inside_a_substitution_reads_no_file() {
    let gate = Gate::new("read-note-substitution");
    let copies = [
        "cp $(ls -t target/x-*.exe | head -1) src/lib.rs",
        "cp $(ls -t target/x-*.exe | tail -n 1) src/lib.rs && cargo build",
        "mv $(ls target | sort | head -1) src/gate.rs",
        "diff $(ls target | cut -c1-9 | head -1) src/lib.rs",
    ];
    for (at, command) in copies.iter().enumerate() {
        let answer = gate.bash(command, &format!("s{at}"));
        assert!(!answer.is_refusal() && answer.context.is_none(), "{command}: {answer:?}");
    }
}

#[test]
fn a_read_mixed_with_a_build_runs_whole() {
    let gate = Gate::new("read-note-build");
    let mixed = [
        "export CLAUDE_KIT_BUILD_WRITER='s|a'; export PATH=\"/k/bin/build-shims:$PATH\"; cargo test -p x 2>&1 | tail -n 5; grep -rn fn src",
        "export CLAUDE_KIT_BUILD_WRITER='s|a'; export PATH=\"/k/bin/build-shims:$PATH\"; cargo check 2>&1 | head -20; grep -rn fn src",
    ];
    for (at, command) in mixed.iter().enumerate() {
        noted(gate.bash(command, &format!("a{at}")), command);
    }
}

#[test]
fn a_command_that_writes_or_cannot_be_told_stays_refused() {
    let gate = Gate::new("read-note-writes");
    let writes = [
        "grep -rn fn src; sed -i s/a/b/ src/gate.rs",
        "sed -i s/a/b/ src/gate.rs; tail -n 3 src/gate.rs",
        "sed -n 'w out.rs' src/gate.rs",
        "grep -rn fn src > hits.txt",
        "grep -rn fn src >> src/gate.rs",
        "grep -rn fn src; echo x > notes.log",
        "grep -rn fn src | tee hits.log",
        "grep -rn fn src; find . -name '*.bak' -delete",
        "find src -name '*.rs' -exec grep -n fn {} +; grep -rn fn src",
        "find src -name '*.rs' | xargs grep -n fn",
        "grep -rn \"$(rm src/gate.rs)\" src",
        "grep -rn fn src; cp src/gate.rs src/copy.rs",
        "grep -rn fn src; git checkout -- src/gate.rs",
        "grep -rn fn src; awk '{print > \"out.rs\"}' src/gate.rs",
        "grep -rn fn src; sort -o src/gate.rs src/gate.rs",
        "rg --pre ./x.sh fn src",
        "grep -rn fn src; trap 'rm src/gate.rs' EXIT",
        "grep -rn fn src; git branch other",
        "grep -rn fn src; GIT_EXTERNAL_DIFF=rm git diff",
        "grep -rn fn src; python x.py",
        "grep -rn 'fn src",
        "cargo check 2>&1 | head -20; grep -rn fn src",
        "grep -rn fn src; find . -flsfile",
        "grep -rn fn src; sort --outp=a src/gate.rs",
        "grep -rn fn src; git -c diff.tool=x diff",
    ];
    for command in writes {
        assert!(gate.bash(command, "a").is_refusal(), "{command}");
    }
    let ps = [
        "Select-String fn src/gate.rs; gci src | ForEach-Object { Remove-Item $_ }",
        "Select-String fn src/gate.rs; (gi a.rs).Delete()",
        "Select-String fn src/gate.rs; & $x",
    ];
    for command in ps.into_iter().chain(["Select-String fn src/gate.rs"]) {
        let answer = gate.ask("PowerShell", json!({ "command": command }), "a");
        assert!(answer.is_refusal(), "{command}: {answer:?}");
    }
}

#[test]
fn the_grep_tool_is_still_refused() {
    let gate = Gate::new("read-note-tool");
    assert!(gate.ask("Grep", json!({ "pattern": "fn", "path": "src" }), "a").is_refusal());
}

#[test]
fn the_note_comes_once_per_check_agent_and_turn_and_every_read_is_counted() {
    let gate = Gate::new("read-note-once");
    let prompted = |at: i64| {
        let repo = kit_base::paths::git_root(env!("CARGO_MANIFEST_DIR"), &kit_base::Env::from_process());
        let turns = kit_store::turn_state::TurnStore { dir: gate.temp.path("state"), uid: None, dry_run: false };
        turns.write(&repo, &json!({ "ts": at }), "request-capture");
    };
    let command = "grep -rn fn src";
    prompted(1);
    noted(gate.bash(command, "a"), command);
    let again = gate.bash(command, "a");
    assert!(!again.is_refusal() && again.context.is_none(), "{again:?}");
    noted(gate.bash(command, "b"), "another agent");
    noted(gate.bash("tail -n 3 src/gate.rs", "a"), "another check");
    prompted(2);
    noted(gate.bash(command, "a"), "a new turn");
    assert_eq!(gate.log().matches("\"event\":\"noted\"").count(), 5, "{}", gate.log());
}
