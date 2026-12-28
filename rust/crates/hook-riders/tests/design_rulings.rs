//! A message about a project's design brings its recorded rulings, with his words (KIT-T2497). The rulings, the question
//! and the relayed message are those of the failure: the question shares no word with the rulings that answer it.

use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_core::{wiring, Event};
use hook_riders::CHECKS;
use kit_store::cache::testing::hydrated;
use serde_json::{json, Value};

const NAME: &str = "design-rulings-notice";
const HOUR: i64 = 3_600_000;
const QUESTION: &str = "What is the final architecture supposed to look like?";
const RELAY: &str = "Another Claude session sent a message:\n<cross-session-message from=\"x\" from-name=\"Work review\">\nSo we match: his design is shared code pieces compiled into one program per machine; no patch files, no run-time wiring.\n</cross-session-message>\n\nThis came from another Claude session.";
const EARLIER: [&str; 3] = [
    "Which oscillator, envelope and filter blocks of the modular plan still have a second copy?",
    "I asked for one set of reusable code that builds one library. Not individual programs.",
    "We even built a visualizer for how the dependency chain worked. I signed off on that as a code structure.",
];
/// Number, title, summary, his words.
const RULINGS: [(u32, &str, &str, &str); 8] = [
    (1, "The bend range field sits under the pitch wheel", "Placement of one field", "Put it under the wheel."),
    (2, "Snare rolls are rare in every genre", "Fewer rolls", "Way too many snare rolls."),
    (3, "A nylon guitar never goes through an amplifier", "Nylon stays clean", "Nylon guitars do not have amps."),
    (4, "Every atomic audio part is one reusable module", "Every oscillator, envelope type and other atomic piece is centralized", "Every part. Every oscillator, every envelope type, every atomic piece that we can make reusable."),
    (5, "Modular top to bottom, like Lego", "One oscillator or filter block with many algorithms", "It needs to be top to bottom modular. An oscillator crate, a filter crate, etc."),
    (6, "Machine, Block, Model, Primitive; each block owns its parameter names", "Primary, secondary or tertiary", "Blocks should also own the responsibility in naming its parameters."),
    (7, "While playback is stopped the chord name shows no chord", "Chord display", "It should say nothing is playing."),
    (8, "One set of reusable code builds one library; no individual programs", "Modular means how the source is organised", "I asked for one set of reusable code that builds one library. Not one compiled program per machine."),
];

struct Session {
    temp: TempDir,
    db: String,
}

impl Session {
    fn new() -> Session {
        let temp = TempDir::new("design-rulings");
        temp.write("repo/.git/HEAD", "ref: refs/heads/main\n");
        temp.write("repo/.git/objects/info/packs", "");
        temp.write("repo/.git/refs/heads/.keep", "");
        temp.write("repo/.ai/config.yml","ids:\n  key: \"ZQ\"\n");
        for (n, title, summary, words) in RULINGS {
            let relates = if n == 6 { "\n\n**Relates:** ZQ-D005" } else { "" };
            let text = format!("---\nid: ZQ-D00{n}\ntitle: {title}\nsummary: {summary}\ndate: 2026-12-27\nsupersedes:\n---\n\n**Maintainer:** \"{words}\"\n\n**Decision:** {summary}.{relates}\n\n**Why:** he said so.\n");
            temp.write(&format!("repo/.ai/decisions/ZQ-D00{n}-ruling.md"), &text);
        }
        let db = hydrated(&temp.path("repo")).get("CLAUDE_KIT_DB").expect("a database").to_string();
        Session { temp, db }
    }

    fn transcript(&self, entries: &[Value]) {
        self.temp.write("t.jsonl", &entries.iter().map(|entry| format!("{entry}\n")).collect::<String>());
    }

    fn call(&self, event: Value, hours: i64) -> TestCall {
        let mut payload = json!({ "session_id": "s1", "cwd": self.temp.path("repo"), "transcript_path": self.temp.path("t.jsonl") });
        payload.as_object_mut().unwrap().extend(event.as_object().unwrap().clone());
        TestCall::new(payload)
            .env("CLAUDE_KIT_DB", &self.db)
            .env("CLAUDE_KIT_TURN_STATE", &self.temp.path("state"))
            .env("CLAUDE_KIT_REGISTRY", &self.temp.path("registry.json"))
            .env("USERPROFILE", &self.temp.path("home"))
            .env("HOME", &self.temp.path("home"))
            .now_ms(TEST_NOW_MS + hours * HOUR)
    }

    fn told(&self, event: Value, hours: i64) -> String {
        let check = CHECKS.iter().find(|check| check.name() == NAME).expect("a listed rider");
        let answer = self.call(event, hours).run(*check).expect("never a fault");
        assert!(!answer.is_refusal(), "it refuses nothing");
        answer.context.unwrap_or_default()
    }

    fn prompt(&self, text: &str, hours: i64) -> String {
        self.told(json!({ "hook_event_name": "UserPromptSubmit", "prompt": text }), hours)
    }
}

fn typed(text: &str) -> Value {
    json!({ "type": "user", "origin": { "kind": "human" }, "message": { "role": "user", "content": text } })
}

fn queued(text: &str) -> Value {
    json!({ "type": "attachment", "attachment": { "type": "queued_command", "prompt": text } })
}

fn tool_use() -> Value {
    json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "tool_input": {} })
}

#[test]
fn a_question_that_names_no_ruling_brings_the_ones_of_the_design_talked_about() {
    let session = Session::new();
    session.transcript(&EARLIER.map(typed));
    let said = session.prompt(QUESTION, 0);
    for id in ["ZQ-D004", "ZQ-D005", "ZQ-D006", "ZQ-D008"] {
        assert!(said.contains(id), "{id}: {said}");
    }
    assert!(said.contains("his words: \"I asked for one set of reusable code"), "{said}");
    assert!(["ZQ-D001", "ZQ-D002", "ZQ-D003"].iter().all(|id| !said.contains(id)), "{said}");
    assert!(said.len() < 3_500, "{} bytes", said.len());
    assert_eq!(session.prompt(QUESTION, 0), "", "the same rulings once in a while");
    assert!(!session.prompt(QUESTION, 1).is_empty(), "again after a while: a compaction may have dropped them");
}

#[test]
fn a_design_another_session_relays_is_set_against_his_words() {
    let session = Session::new();
    session.transcript(&[]);
    let said = session.prompt(RELAY, 0);
    assert!(said.contains("another session's message") && said.contains("is not the maintainer's ruling"), "{said}");
    assert!(said.contains("Not one compiled program per machine."), "{said}");
}

#[test]
fn a_message_sent_while_a_turn_runs_is_answered_at_the_next_tool_call() {
    let session = Session::new();
    let mut entries: Vec<Value> = EARLIER.map(typed).to_vec();
    session.transcript(&entries);
    assert_eq!(session.told(tool_use(), 0), "", "the first event sets the mark");
    entries.push(queued("That was the plan"));
    session.transcript(&entries);
    assert!(session.told(tool_use(), 0).contains("ZQ-D008"));
    assert_eq!(session.told(tool_use(), 1), "", "read once");
    entries.push(queued(RELAY));
    session.transcript(&entries);
    assert!(session.told(tool_use(), 1).contains("another session's message"));
}

/// A framework's submodule may hold decisions and no `config.yml`, so the database holds no project for it.
#[test]
fn a_framework_folder_with_no_project_key_does_not_stop_the_check() {
    let session = Session::new();
    session.temp.write("repo/.gitmodules", "[submodule \"rapid-game\"]\n\tpath = rapid-game\n");
    session.temp.write("repo/rapid-game/.git", "gitdir: ../.git/modules/rapid-game\n");
    session.temp.write("repo/.git/modules/rapid-game/HEAD", "ref: refs/heads/main\n");
    session.temp.write("repo/.git/modules/rapid-game/objects/info/packs", "");
    session.temp.write("repo/.git/modules/rapid-game/refs/heads/.keep", "");
    session.temp.write("repo/rapid-game/.ai/decisions/RG-D001-default.md", "---\nid: RG-D001\ntitle: A default\n---\n\nNative.\n");
    session.transcript(&EARLIER.map(typed));
    let check = *CHECKS.iter().find(|check| check.name() == NAME).expect("a listed rider");
    session.temp.write("kit/frameworks/rapid-game.md", "---\nname: rapid-game\ndetect:\n  submodule: rapid-game\n---\n\nContract.\n");
    let kit = session.temp.path("kit");
    for (folder, hours, brings) in [("repo", 0, "Not one compiled program per machine."), ("repo/rapid-game", 1, "")] {
        let event = json!({ "hook_event_name": "UserPromptSubmit", "prompt": RELAY, "cwd": session.temp.path(folder) });
        let answer = session.call(event, hours).kit_root(&kit).run(check).expect("a folder with no project key is no fault");
        let said = answer.context.unwrap_or_default();
        assert!(said.contains(brings) && said.is_empty() == brings.is_empty(), "{folder}: {said}");
    }
}

#[test]
fn other_messages_bring_nothing() {
    let session = Session::new();
    session.transcript(&EARLIER.map(typed));
    let report = "<agent-message from=\"a1\">\n[Subagent hand-back] the design is done\n</agent-message>";
    let notice = "<task-notification><status>completed</status><summary>design plan</summary></task-notification>";
    for text in ["Nope", "That's right.", "go", "Push it and tell me the sha.", report, notice] {
        assert_eq!(session.prompt(text, 0), "", "{text}");
    }
    let of_agent = json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "agent_id": "a1" });
    assert_eq!(session.told(of_agent, 0), "");
}

#[test]
fn it_stays_inside_its_budget() {
    let session = Session::new();
    let output = json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "content": "x".repeat(20_000) }] } });
    let mut entries = vec![output; 100];
    entries.extend(EARLIER.map(typed));
    session.transcript(&entries);
    let check = *CHECKS.iter().find(|check| check.name() == NAME).expect("a listed rider");
    let event = json!({ "hook_event_name": "UserPromptSubmit", "prompt": QUESTION });
    session.call(event, 0).assert_within(check, check.budget()).expect("never a fault");
}

#[test]
fn an_event_without_a_new_message_starts_no_program_wherever_it_runs() {
    let session = Session::new();
    session.transcript(&EARLIER.map(typed));
    session.temp.write("repo/sub/.git", "gitdir: ../.git/modules/sub\n");
    session.temp.write("outside/file.txt", "");
    let check = *CHECKS.iter().find(|check| check.name() == NAME).expect("a listed rider");
    for cwd in ["repo", "repo/sub", "outside"] {
        for agent in ["", "a1"] {
            let event = json!({ "hook_event_name": "PostToolUse", "tool_name": "Read", "agent_id": agent, "cwd": session.temp.path(cwd) });
            session.call(event, 0).assert_within(check, check.budget()).expect("never a fault");
        }
    }
}

#[test]
fn it_runs_on_prompts_and_after_every_tool() {
    for (event, subject) in [(Event::UserPromptSubmit, ""), (Event::PostToolUse, "Read"), (Event::PostToolUse, "Bash")] {
        assert!(wiring::hooks_for(event, subject).iter().any(|wired| wired.hook == NAME), "{event:?} {subject}");
    }
}
