//! Every rule of tier 2 in the kit's own register reaches each reader it names, in the projects it holds in and in no
//! other, when its work begins, once.

use hook_core::testing::{TempDir, TestCall};
use hook_core::{wiring, Check, Event};
use hook_riders::CHECKS;
use kit_base::Env;
use kit_store::rules::render::at_start;
use kit_store::rules::shown::{forget, note_refusal};
use kit_store::rules::{Act, Kind, Reader, Register, Rule};
use serde_json::{json, Value};

const NAME: &str = "rules-notice";
const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const HOUR_MS: i64 = 3_600_000;
/// Noon, so no case is at night but those that say so.
const NOON_MS: i64 = 1_767_355_200_000;
const QUIET: &str = "Judge every game picture as a hostile critic";

fn check() -> &'static dyn Check {
    *CHECKS.iter().find(|check| check.name() == NAME).expect("a listed check")
}

struct Place(TempDir);

impl Place {
    fn new(label: &str) -> Place {
        let dir = TempDir::new(label);
        for repo in ["site", "game", "rapid", "kit"] {
            dir.write(&format!("{repo}/.git/HEAD"), "ref: refs/heads/main\n");
            dir.write(&format!("{repo}/.git/objects/info/packs"), "");
            dir.write(&format!("{repo}/.git/refs/heads/.keep"), "");
            dir.write(&format!("{repo}/.ai/config.yml"), "ids:\n  key: ZQ\n");
            dir.write(&format!("{repo}/src/a.rs"), "");
        }
        dir.write("game/Cargo.toml", "[dependencies]\nbevy = \"1\"\n");
        dir.write("rapid/rapid-game/rust/Cargo.toml", "");
        dir.write("kit/package.json", "{\"name\":\"claude-kit\"}");
        Place(dir)
    }

    fn env(&self) -> Env {
        Env::from_pairs([
            ("CLAUDE_KIT_REGISTRY", self.0.path("registry.json").as_str()),
            ("CLAUDE_KIT_TURN_STATE", &self.0.path("state")),
            ("USERPROFILE", &self.0.path("home")),
            ("HOME", &self.0.path("home")),
        ])
    }

    fn call(&self, repo: &str, session: &str, agent: &str, event: &Value, now_ms: i64) -> TestCall {
        let mut payload = json!({ "session_id": session, "cwd": self.0.path(repo) });
        payload.as_object_mut().unwrap().extend(event.as_object().unwrap().clone());
        if !agent.is_empty() {
            payload["agent_id"] = json!("a1");
            payload["agent_type"] = json!(agent);
        }
        let call = TestCall::new(payload).cwd(&self.0.path(repo)).kit_root(KIT).now_ms(now_ms);
        ["CLAUDE_KIT_REGISTRY", "CLAUDE_KIT_TURN_STATE", "USERPROFILE", "HOME"].into_iter().fold(call, |call, name| {
            let value = self.env().get(name).unwrap_or_default().to_string();
            call.env(name, &value)
        })
    }

    fn told(&self, repo: &str, session: &str, agent: &str, event: &Value) -> String {
        self.told_at(repo, session, agent, event, NOON_MS)
    }

    fn told_at(&self, repo: &str, session: &str, agent: &str, event: &Value, now_ms: i64) -> String {
        let answer = self.call(repo, session, agent, event, now_ms).run(check()).expect("never a fault");
        assert!(!answer.is_refusal(), "it refuses nothing");
        answer.context.unwrap_or_default()
    }

    /// An event that begins `act` in `repo`.
    fn beginning(&self, act: Act, repo: &str) -> Value {
        let tool = |name: &str, input: Value| json!({ "hook_event_name": "PreToolUse", "tool_name": name, "tool_input": input });
        let shell = |command: &str| tool("Bash", json!({ "command": command }));
        match act {
            Act::Edit | Act::KitEdit => tool("Edit", json!({ "file_path": self.0.path(&format!("{repo}/src/a.rs")), "old_string": "a", "new_string": "b" })),
            Act::Build => shell("cd rust && cargo test -p a"),
            Act::Commit => shell("git commit -m x"),
            Act::Dispatch => tool("Agent", json!({ "description": "Do it", "prompt": "Do it." })),
            Act::Question => tool("AskUserQuestion", json!({ "questions": [] })),
            Act::Report => prompt("<task-notification>\n<task-id>a1</task-id>\n<status>completed</status>\n</task-notification>"),
            Act::Record => shell("t decide --file a.md"),
            Act::Fault => shell("cap bug \"x\" --project claude-kit"),
            Act::Measure => shell("cargo bench"),
            Act::Run => shell("target/run/game-a.exe --quiet"),
            Act::Picture => tool("Read", json!({ "file_path": "shots/one.png" })),
            Act::HandOff => shell("t uat --run a --do b"),
            Act::Analysis => prompt("Review the whole thing."),
            Act::Block | Act::Night | Act::Finish => prompt("Go on."),
        }
    }
}

fn prompt(text: &str) -> Value {
    json!({ "hook_event_name": "UserPromptSubmit", "prompt": text })
}

fn repo_of(rule: &Rule, act: Act) -> &'static str {
    match rule.project {
        _ if act == Act::KitEdit => "kit",
        Kind::Any => "site",
        Kind::Game => "game",
        Kind::RapidGame => "rapid",
    }
}

/// The acts of a rule that a reader can begin.
fn reached(rule: &Rule, reader: Reader) -> Vec<Act> {
    let of_main = [Act::Question, Act::Report, Act::Night, Act::Analysis];
    rule.acts.iter().copied().filter(|act| *act != Act::Finish && (reader == Reader::Main || !of_main.contains(act))).collect()
}

#[test]
fn every_rule_of_tier_2_reaches_its_readers_when_its_work_begins_and_once() {
    let place = Place::new("rules-all");
    let register = Register::read(KIT).unwrap();
    let mut told = 0;
    for rule in register.rules.iter().filter(|rule| rule.tier == 2) {
        for (reader, agent) in [(Reader::Main, ""), (Reader::Writer, "claude-kit:implementer"), (Reader::ReadOnly, "Explore")] {
            if !rule.is_for(reader) || at_start(rule, reader) {
                continue;
            }
            for act in reached(rule, reader) {
                let session = format!("{}-{}-{}", rule.id, reader.name(), act.name());
                let repo = repo_of(rule, act);
                let now_ms = if act == Act::Night { NOON_MS + 12 * HOUR_MS } else { NOON_MS };
                if act == Act::Block {
                    note_refusal(&place.env(), &session, if agent.is_empty() { "" } else { "a1" });
                }
                let event = place.beginning(act, repo);
                let said = place.told_at(repo, &session, agent, &event, now_ms);
                assert!(said.contains(&format!("\n- {}", rule.line)) && said.contains(&format!("`q rules {}`", rule.topic)), "{session}: {said}");
                let again = place.told_at(repo, &session, agent, &event, now_ms);
                assert!(!again.contains(&rule.line), "{session} twice: {again}");
                told += 1;
            }
        }
    }
    assert!(told > 50, "{told} showings");
}

#[test]
fn a_rule_of_games_stays_out_of_other_projects() {
    let place = Place::new("rules-kind");
    for act in Act::ALL {
        let said = place.told("site", &format!("s-{}", act.name()), "", &place.beginning(*act, "site"));
        assert!(!said.contains(QUIET) && !said.contains("RapidGame") && !said.contains("RG_UNATTENDED"), "{}: {said}", act.name());
    }
    assert!(place.told("game", "s1", "", &prompt("Make the stone texture rougher")).contains(QUIET), "asked before the work");
    let game = place.told("game", "s2", "", &place.beginning(Act::Edit, "game"));
    assert!(!game.contains("RapidGame"), "a game without the framework: {game}");
}

#[test]
fn a_reader_is_told_what_is_for_it_alone() {
    let place = Place::new("rules-reader");
    let build = place.beginning(Act::Build, "site");
    assert!(place.told("site", "s1", "", &build).contains("While a build runs"));
    assert_eq!(place.told("site", "s1", "claude-kit:implementer", &build), "", "its definition carries the rules of a build");
    let filed = place.told("site", "s1", "Explore", &place.beginning(Act::Fault, "site"));
    assert!(filed.contains("gets a prevention") && !filed.contains("File every ruling"), "{filed}");
}

#[test]
fn what_was_shown_comes_again_once_the_conversation_is_emptied() {
    let place = Place::new("rules-again");
    let commit = place.beginning(Act::Commit, "site");
    let first = place.told("site", "s1", "", &commit);
    assert!(!first.is_empty() && place.told("site", "s1", "", &commit).is_empty());
    forget(&place.env(), "s1");
    assert_eq!(place.told("site", "s1", "", &commit), first);
}

#[test]
fn the_rule_of_the_night_comes_each_night_and_not_by_day() {
    let place = Place::new("rules-night");
    let at = |hours: i64| place.told_at("site", "s1", "", &prompt("Go on."), NOON_MS + hours * HOUR_MS);
    assert_eq!(at(10), "", "10 PM");
    assert!(at(11).contains("work unaided"), "11 PM");
    assert_eq!((at(20).as_str(), at(21).as_str()), ("", ""), "8 and 9 AM");
    assert!(at(36).contains("work unaided"), "the next midnight");
}

#[test]
fn a_command_that_only_names_a_word_begins_nothing() {
    let place = Place::new("rules-words");
    for command in ["ls target", "q code cargo --path src", "echo git commit", "git status", "cat uat.txt", "git log --oneline"] {
        let said = place.told("site", "s1", "", &json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } }));
        assert_eq!(said, "", "{command}");
    }
    let store = json!({ "hook_event_name": "PreToolUse", "tool_name": "Write", "tool_input": { "file_path": place.0.path("site/.ai/notes/a.md") } });
    assert_eq!(place.told("site", "s1", "", &store), "");
}

#[test]
fn it_keeps_its_time_and_runs_where_work_begins() {
    let place = Place::new("rules-cost");
    for act in [Act::Edit, Act::Build, Act::Dispatch, Act::Report] {
        place.call("rapid", "s1", "", &place.beginning(act, "rapid"), NOON_MS).assert_within(check(), check().budget()).expect("never a fault");
    }
    for (event, tool) in [(Event::PreToolUse, "Edit"), (Event::PreToolUse, "Bash"), (Event::PreToolUse, "Agent"), (Event::PreToolUse, "Read"), (Event::UserPromptSubmit, ""), (Event::PostToolUse, "Agent")] {
        assert!(wiring::hooks_for(event, tool).iter().any(|line| line.hook == NAME), "{event:?} {tool}");
    }
}
