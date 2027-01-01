//! A fresh project in which one check judges one shell call. Commands are data and are never run.

use std::collections::BTreeSet;

use hook_core::testing::{TempDir, TestCall};
use hook_core::{wiring, Answer, Check, Event};
use hook_service::hooks::ported;
use serde_json::{json, Value};

pub const KIT_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
pub const AGENT: &str = "a1";
pub const BASH: &str = "Bash";
pub const POWERSHELL: &str = "PowerShell";

pub struct Project(pub TempDir);

impl Project {
    pub fn new() -> Project {
        let temp = TempDir::new("kitform");
        for (file, text) in [
            ("repo/.ai/config.yml", "project_key: KIT\n"),
            ("repo/Cargo.toml", "[package]\nname = \"a\"\nversion = \"0.1.0\"\n"),
            ("repo/src/a.rs", "fn main() {}\n"),
            // An empty repo by hand: a project is made for every call judged.
            ("repo/.git/HEAD", "ref: refs/heads/main\n"),
            (
                "repo/.git/config",
                "[core]\n\trepositoryformatversion = 0\n\tbare = false\n[remote \"origin\"]\n\turl = https://github.com/someone-else/a.git\n",
            ),
            ("repo/.git/objects/info/none", ""),
            ("repo/.git/refs/heads/.none", ""),
            // A repo beside it that has not adopted the kit.
            ("plain/.git/HEAD", "ref: refs/heads/main\n"),
            ("plain/.git/config", "[core]\n\trepositoryformatversion = 0\n\tbare = false\n"),
            ("plain/.git/objects/info/none", ""),
            ("plain/.git/refs/heads/.none", ""),
            ("home/projects/p/s1.jsonl", ""),
            ("home/projects/p/s1/subagents/agent-a1.jsonl", ""),
        ] {
            temp.write(file, text);
        }
        Project(temp)
    }

    /// The call `payload` names, made in `folder` of the project.
    pub fn call(&self, folder: &str, mut payload: Value) -> TestCall {
        let cwd = self.0.path(folder);
        for (name, value) in [("session_id", "s1"), ("cwd", &cwd),("transcript_path", &self.0.path("home/projects/p/s1.jsonl"))] {
            payload[name] = json!(value);
        }
        let mut call = TestCall::new(payload).kit_root(KIT_ROOT).env("CLAUDE_KIT_PIN_FETCH", "0").env("PATH", &std::env::var("PATH").unwrap_or_default());
        for (name, below) in [
            ("HOME", "home"), ("USERPROFILE", "home"), ("CLAUDE_HOME", "home"), ("TEMP", "temp"), ("TMP", "temp"),
            ("CLAUDE_KIT_REGISTRY", "registry.json"), ("CLAUDE_KIT_DB", "none.db"), ("CLAUDE_KIT_TURN_STATE", "state"),
            ("CLAUDE_KIT_REAP_STAMP_DIR", "reap"), ("CLAUDE_KIT_BUILD_SLOT_DIR", "slots"), ("CLAUDE_KIT_BUG_STORE", "bugs"),
            ("CLAUDE_KIT_CACHE_DIR", "cache"), ("CLAUDE_KIT_HOLDERS_DIR", "holders"), ("CLAUDE_KIT_HOOK_SERVICE_DIR", "service"),
        ] {
            call = call.env(name, &self.0.path(below));
        }
        call
    }
}

pub fn judge(check: &dyn Check, event: Event, tool: &str, agent: &str, command: &str) -> Answer {
    judge_in("repo", check, event, tool, agent, command)
}

fn payload_of(check: &dyn Check, event: Event, tool: &str, agent: &str, command: &str) -> Value {
    json!({
        "hook_event_name": event.name(), "tool_name": tool, "tool_use_id": "u1", "agent_id": agent,
        "tool_input": { "command": command, "description": "d", "run_in_background": check.name() == "row-tag" },
        "tool_response": { "stdout": "" },
    })
}

/// Whether the check refuses the command of a Bash call as it is written, its further readings left out.
#[allow(dead_code)]
pub fn refuses_as_written(check: &dyn Check, event: Event, agent: &str, command: &str) -> bool {
    let project = Project::new();
    let call = project.call("repo", payload_of(check, event, BASH, agent, command)).build();
    check.run(&call).is_ok_and(|answer| answer.is_refusal())
}

pub fn judge_in(folder: &str, check: &dyn Check, event: Event, tool: &str, agent: &str, command: &str) -> Answer {
    let payload = payload_of(check, event, tool, agent, command);
    let run = || Project::new().call(folder, payload.clone()).run(check);
    // A busy machine can keep git from a project just written: one more try, in a new one.
    run().or_else(|_| run()).unwrap_or_else(|error| panic!("{} on {command}: {error:?}", check.name()))
}

/// The checks some shell call reaches.
pub fn shell_checks(event: Event) -> Vec<&'static dyn Check> {
    let names: BTreeSet<&str> = [BASH, POWERSHELL].iter().flat_map(|tool| wiring::hooks_for(event, tool)).map(|line| line.hook).collect();
    ported().into_iter().filter(|check| names.contains(check.name())).collect()
}
