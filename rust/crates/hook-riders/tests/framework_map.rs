//! An agent gets the framework's map with its first tool result; a message or a brief brings a row once a session.

use hook_core::testing::{TempDir, TestCall};
use hook_core::{wiring, Check};
use hook_riders::CHECKS;
use serde_json::{json, Value};

const NAME: &str = "framework-map-notice";
const CONTRACT: &str = "---\nname: demo-engine\ndetect:\n  submodule: demo-engine\n  paths:\n    - demo-engine/src\ncrates: demo-engine/docs/CRATES.md\n---\n\n**One home.** Why.\n";
const MAP: &str = "| Work | Use | Read first | Words |\n| --- | --- | --- | --- |\n| Roads | `de-roads` | `docs/ROADS.md` | road, roads |\n| Sound | `de-sound` | `docs/SOUND.md` | sound |\n";

struct Game(TempDir);

impl Game {
    fn new(label: &str) -> Game {
        let dir = TempDir::new(label);
        for repo in ["game", "bare", "web"] {
            dir.write(&format!("{repo}/.git/HEAD"), "ref: refs/heads/main\n");
            dir.write(&format!("{repo}/.git/objects/info/packs"), "");
            dir.write(&format!("{repo}/.git/refs/heads/.keep"), "");
            dir.write(&format!("{repo}/.ai/config.yml"), "ids:\n  key: ZQ\n");
        }
        dir.write("kit/frameworks/demo-engine.md", CONTRACT);
        dir.write("game/demo-engine/src/lib.rs", "");
        dir.write("game/demo-engine/docs/START.md", MAP);
        dir.write("bare/demo-engine/src/lib.rs", "");
        Game(dir)
    }

    fn call(&self, repo: &str, session: &str, event: Value) -> TestCall {
        let mut payload = json!({ "session_id": session, "cwd": self.0.path(repo) });
        payload.as_object_mut().unwrap().extend(event.as_object().unwrap().clone());
        TestCall::new(payload)
            .cwd(&self.0.path(repo))
            .kit_root(&self.0.path("kit"))
            .env("CLAUDE_KIT_REGISTRY", &self.0.path("registry.json"))
            .env("CLAUDE_KIT_TURN_STATE", &self.0.path("state"))
            .env("LOCALAPPDATA", &self.0.path("home/local"))
            .env("USERPROFILE", &self.0.path("home"))
            .env("HOME", &self.0.path("home"))
    }

    fn told(&self, repo: &str, session: &str, event: Value) -> String {
        let answer = self.call(repo, session, event).run(check()).expect("never a fault");
        assert!(!answer.is_refusal(), "it refuses nothing");
        answer.context.unwrap_or_default()
    }
}

fn check() -> &'static dyn Check {
    *CHECKS.iter().find(|check| check.name() == NAME).expect("a listed check")
}

fn prompt(text: &str) -> Value {
    json!({ "hook_event_name": "UserPromptSubmit", "prompt": text })
}

fn brief(description: &str, prompt: &str) -> Value {
    json!({ "hook_event_name": "PreToolUse", "tool_name": "Agent", "tool_input": { "description": description, "prompt": prompt } })
}

fn result(agent: &str) -> Value {
    json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "tool_input": { "file_path": "a" }, "agent_id": agent })
}

#[test]
fn an_agents_first_result_carries_the_map_and_no_later_one() {
    let game = Game::new("map-agent");
    let first = game.told("game", "s1", result("a1"));
    assert!(first.starts_with("--- THIS PROJECT USES demo-engine ---"), "{first}");
    assert!(first.contains("  - Roads: de-roads. Read docs/ROADS.md.") && first.contains("  - Sound:"), "{first}");
    assert_eq!(game.told("game", "s1", result("a1")), "");
    assert_eq!(game.told("game", "s1", result("a2")), first, "another agent has its own");
    let main = json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "tool_input": { "file_path": "a" } });
    assert_eq!(game.told("game", "s1", main), "", "the main thread got it at its start");
}

#[test]
fn a_message_brings_a_row_once_a_session() {
    let game = Game::new("map-prompt");
    let told = game.told("game", "s1", prompt("Can the roads be straighter?"));
    assert!(told.contains("  - Roads: de-roads. Read docs/ROADS.md. (demo-engine)") && !told.contains("Sound"), "{told}");
    assert_eq!(game.told("game", "s1", prompt("And that other road?")), "");
    assert!(game.told("game", "s1", prompt("A road sound")).contains("Sound"), "another row is new");
    assert!(game.told("game", "s2", prompt("The road")).contains("Roads"), "another session is told");
    assert_eq!(game.told("game", "s2", prompt("Thank you.")), "");
}

#[test]
fn a_brief_brings_the_row_it_opens_with_and_shares_the_once_with_messages() {
    let game = Game::new("map-brief");
    let long = format!("[job: build]\n[paths: a/sound.rs]\nLay them out. {} The sound comes last.", "More words. ".repeat(80));
    let told = game.told("game", "s1", brief("[Opus 5.6] Straighter roads", &long));
    assert!(told.contains("Roads") && !told.contains("Sound"), "{told}");
    assert_eq!(game.told("game", "s1", prompt("The road")), "");
}

#[test]
fn without_a_map_no_row_is_shown_and_without_a_framework_nothing() {
    let game = Game::new("map-without");
    assert_eq!(game.told("bare", "s1", prompt("The road")), "");
    assert!(game.told("bare", "s1", result("a1")).contains("no map"));
    for event in [prompt("The road"), brief("The road", "x"), result("a3")] {
        assert_eq!(game.told("web", "s1", event), "");
    }
}

#[test]
fn it_starts_no_program_and_keeps_its_time() {
    let game = Game::new("map-cost");
    for event in [prompt("The road"), brief("The road", "x"), result("a1")] {
        game.call("game", "s1", event).assert_within(check(), check().budget()).expect("never a fault");
    }
}

#[test]
fn it_runs_where_work_is_taken_up() {
    for (event, tool) in [(hook_core::Event::PreToolUse, "Agent"), (hook_core::Event::PostToolUse, "Read"), (hook_core::Event::UserPromptSubmit, "")] {
        assert!(wiring::hooks_for(event, tool).iter().any(|line| line.hook == NAME), "{event:?}");
    }
}
