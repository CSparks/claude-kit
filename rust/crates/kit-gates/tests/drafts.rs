//! A draft is judged as the live checks judge it, and judging it leaves nothing behind.

use hook_core::testing::{TempDir, TestCall};
use hook_core::{riders, wiring, Event};
use kit_base::{Clock, Env};
use kit_gates::{run, Dry, NOT_OF_THE_REPLY, REPLY_CHECKS};
use kit_store::cache::testing::hydrated;
use kit_store::command::Answer;
use serde_json::{json, Value};

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const REFUSED: i32 = 2;
/// 2026-12-30T12:00:00Z, outside the hours in which no question is asked.
const NOON: i64 = 1_798_632_000_000;

const PLAIN: &str = "The mesher lane is wired; the second lane comes next in the same pass.";
const HEADED: &str = "It is wired.\n\n**What changed**\n- one lane\n- a second lane\n\n**What is left**\n- the kerb\n- the bridge";
const FAULTS: &str = "Two known faults are still open: the kerb seam and the bridge gap.";
const WAITS: &str = "The mesher lane is half done. Want me to wire the second lane too?";

/// A project of its own with a session in it, on a machine that is empty otherwise.
struct Place {
    temp: TempDir,
    env: Env,
}

impl Place {
    fn new(name: &str) -> Place {
        let temp = TempDir::new(name);
        temp.write("repo/.ai/config.yml", "ids:\n  key: \"DRY\"\n");
        temp.write("repo/.ai/decisions/DRY-D001-kerb.md", "---\nid: DRY-D001\ntitle: Kerbs share meshes across cells\nstatus: decided\n---\n\n**Decision:** Every kerb mesh is shared across cells.\n");
        // Older than the turn, so none of them is this turn's work.
        for file in ["repo/.ai/config.yml", "repo/.ai/decisions/DRY-D001-kerb.md"] {
            let long_ago = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1);
            std::fs::File::options().write(true).open(temp.path(file)).and_then(|file| file.set_modified(long_ago)).expect("an old file");
        }
        let init = std::process::Command::new("git").args(["init", "-q", &temp.path("repo")]).status().expect("git runs");
        assert!(init.success());
        let said = json!({ "type": "user", "timestamp": "2026-12-30T11:59:00.000Z", "message": { "role": "user", "content": "Carry on with the mesher." } });
        temp.write("s1.jsonl", &format!("{said}\n"));
        let mut env = hydrated(&temp.path("repo"));
        for (name, below) in [("HOME", "home"), ("USERPROFILE", "home"), ("CLAUDE_HOME", "home/.claude"), ("CLAUDE_KIT_TURN_STATE", "state"), ("CLAUDE_KIT_HOLDERS_DIR", "holders"), ("CLAUDE_KIT_REGISTRY", "registry.json"), ("CLAUDE_KIT_BUG_STORE", "bugs")] {
            env.set(name, &temp.path(below));
        }
        std::fs::create_dir_all(temp.path("home/.claude")).unwrap();
        env.remove("CLAUDE_CODE_SESSION_ID");
        Place { temp, env }
    }

    fn dry(&self) -> Dry {
        let repo = self.temp.path("repo");
        Dry { env: self.env.clone(), cwd: self.temp.path(""), dir: repo.clone(), store_root: repo, kit_root: KIT.to_string(), clock: Clock::fixed(NOON, 0) }
    }

    fn ask(&self, gate: &str, line: &[&str]) -> Answer {
        run(&self.dry(), gate, &line.iter().map(|word| word.to_string()).collect::<Vec<_>>())
    }

    fn draft(&self, gate: &str, file: &str, text: &str) -> Answer {
        self.temp.write(file, text);
        self.ask(gate, &["--draft", file, "--transcript", &self.temp.path("s1.jsonl")])
    }

    fn live(&self, reply: &str) -> Vec<&'static str> {
        let refuses = |check: &&&dyn hook_core::Check| {
            let payload = json!({ "hook_event_name": "Stop", "session_id": "s1", "cwd": self.temp.path("repo"), "transcript_path": self.temp.path("s1.jsonl"),
                "stop_hook_active": false, "last_assistant_message": reply });
            let mut call = TestCall::new(payload).cwd(&self.temp.path("repo")).kit_root(KIT).now_ms(NOON).build();
            call.env = self.env.for_event();
            check.run(&call).expect("the check runs").is_refusal()
        };
        REPLY_CHECKS.iter().filter(refuses).map(|check| check.name()).collect()
    }
}

/// The checks a dry run names as refusing.
fn refusing(answer: &Answer) -> Vec<&str> {
    answer.stdout.lines().filter_map(|line| line.strip_prefix("== ")?.strip_suffix(" ==")).collect()
}

#[test]
fn every_stop_check_is_run_on_a_draft_or_named_as_no_judge_of_it() {
    let wired = wiring::hooks_for(Event::Stop, "").into_iter().map(|wired| wired.hook);
    let ridden = riders::RIDERS.iter().filter(|rider| rider.event == Event::Stop).map(|rider| rider.hook);
    let judged: Vec<&str> = REPLY_CHECKS.iter().map(|check| check.name()).collect();
    for hook in wired.chain(ridden) {
        assert!(judged.contains(&hook) != NOT_OF_THE_REPLY.contains(&hook), "{hook} belongs on one of the two lists of kit-gates' reply.rs");
    }
}

#[test]
fn a_reply_meets_the_verdict_of_the_live_checks_and_is_remembered_by_none() {
    for (at, reply) in [PLAIN, HEADED, FAULTS].into_iter().enumerate() {
        let place = Place::new(&format!("gates-reply-{at}"));
        let first = place.draft("reply", "reply.txt", reply);
        let second = place.draft("reply", "reply.txt", reply);
        assert_eq!(first, second, "a dry run changed what the next one says");
        let live = place.live(reply);
        assert_eq!(refusing(&first), live, "{}", first.stdout);
        assert_eq!(first.code, if live.is_empty() { 0 } else { REFUSED }, "{}", first.stdout);
        assert!(live.is_empty() == (reply == PLAIN), "{reply}: {live:?}");
    }
}

#[test]
fn a_reply_that_asks_him_in_prose_is_refused_and_filed_nowhere() {
    let place = Place::new("gates-reply-waits");
    let refused = place.draft("reply", "reply.txt", WAITS);
    assert_eq!((refused.code, refusing(&refused).contains(&"prose-ask-gate")), (REFUSED, true), "{}", refused.stdout);
    assert!(refused.stdout.contains("Nothing was filed in the kit store.") && !refused.stdout.contains("BLOCK TRIAGE"), "{}", refused.stdout);
}

#[test]
fn several_drafts_are_judged_in_one_call_each_under_its_name() {
    let place = Place::new("gates-several");
    place.temp.write("good.txt", PLAIN);
    place.temp.write("bad.txt", HEADED);
    let transcript = place.temp.path("s1.jsonl");
    let all = place.ask("reply", &["--draft", "good.txt", "bad.txt", "missing.txt", "--transcript", &transcript]);
    assert_eq!(all.code, REFUSED);
    let at = |text: &str| all.stdout.find(text).unwrap_or_else(|| panic!("{text} is not in {}", all.stdout));
    assert!(at("=== good.txt ===") < at("PASS:") && at("PASS:") < at("=== bad.txt ===") && at("=== bad.txt ===") < at("== closing-reply-gate =="));
    assert!(all.stdout.ends_with("1 of 3 drafts passed.\n") && all.stderr.contains("cannot read missing.txt (ENOENT"), "{all:?}");
    assert_eq!(place.ask("reply", &["--draft", "good.txt", "good.txt", "--transcript", &transcript]).code, 0);
}

#[test]
fn a_call_that_judges_nothing_is_no_pass() {
    let place = Place::new("gates-unusable");
    place.temp.write("empty.txt", " \n");
    for (gate, line, said) in [
        ("plan", vec!["--draft", "a"], "--draft is the dry run of question, reply, agent"),
        ("reply", vec!["--draft"], "give the draft file"),
        ("reply", vec!["--draft", "empty.txt"], "holds no reply text"),
        ("agent", vec!["--draft", "empty.txt"], "as JSON"),
        ("reply", vec!["--check", "a"], "is the dry run of the question gate"),
        ("question", vec!["--check"], "give at least one option label"),
    ] {
        let answer = place.ask(gate, &line);
        assert!(answer.code == 1 && answer.stderr.contains(said) && answer.stdout.is_empty(), "{gate} {line:?}: {answer:?}");
    }
    let gone = Dry { dir: place.temp.path("gone"), ..place.dry() };
    let answer = run(&gone, "reply", &["--draft".to_string(), "empty.txt".to_string()]);
    assert!(answer.code == 1 && answer.stderr.contains("is not a directory"), "{answer:?}");
}

fn questionnaire(first: &str, described: &str) -> Value {
    json!([{ "header": "Kerb height", "question": "How high should Claude build the kerbs of the harbour road?", "options": [
        { "label": first, "description": "The kerb stands twelve centimetres high, for example at the harbour crossing." },
        { "label": "Low kerbs", "description": described }
    ] }])
}

const SUMMARY: &str = "The kerbs of the harbour road need a height before the next build. High kerbs stand twelve centimetres and keep lorries off the pavement, and cost one more texture. Low kerbs stand four centimetres, look flat from the camera and cost nothing. High kerbs are the better pick because the camera sees them.";

#[test]
fn a_questionnaire_that_passes_keeps_its_summary_for_the_live_call() {
    let place = Place::new("gates-question");
    let questions = questionnaire("(Recommended) High kerbs", "The kerb stands four centimetres high, for example at the ferry ramp.");
    let live = || {
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "AskUserQuestion", "cwd": place.temp.path("repo"), "tool_input": { "questions": questions } });
        let mut call = TestCall::new(payload).cwd(&place.temp.path("repo")).kit_root(KIT).now_ms(NOON).build();
        call.env = place.env.for_event();
        hook_question_gates::CHECK.run(&call).expect("the gates run")
    };
    let bare = place.draft("question", "bare.json", &questions.to_string());
    assert_eq!((bare.code, refusing(&bare)), (REFUSED, vec!["question-summary-kept"]), "{}", bare.stdout);
    assert!(live().is_refusal(), "nothing was kept yet");

    let passed = place.draft("question", "full.json", &json!({ "summary": SUMMARY, "questions": questions }).to_string());
    assert_eq!(passed.code, 0, "{}", passed.stdout);
    assert!(passed.stdout.contains("PASS: every PreToolUse questionnaire gate") && passed.stdout.contains("1 decisions in force"), "{}", passed.stdout);
    assert!(live().user_message.is_some_and(|text| text.ends_with(SUMMARY)));

    let thin = place.draft("question", "thin.json", &json!({ "summary": "High or low?", "questions": questions }).to_string());
    assert_eq!(refusing(&thin), ["question-brief (summary above the call)"], "{}", thin.stdout);
}

#[test]
fn a_refused_questionnaire_is_mended_beside_its_draft() {
    let place = Place::new("gates-mend");
    let questions = questionnaire("High kerbs", "Recommended: the kerb stands four centimetres high, for example at the ferry ramp.");
    let refused = place.draft("question", "asked.JSON", &json!({ "summary": SUMMARY, "questions": questions }).to_string());
    assert_eq!(refused.code, REFUSED);
    assert!(refusing(&refused).contains(&"question-gate") && refused.stdout.contains("SKELETON: asked.fixed.json holds"), "{}", refused.stdout);
    let fixed: Value = serde_json::from_str(&std::fs::read_to_string(place.temp.path("asked.fixed.json")).unwrap()).unwrap();
    assert_eq!((&fixed["summary"], &fixed["questions"][0]["options"][0]["label"]), (&json!(SUMMARY), &json!("(Recommended) Low kerbs")));
}

#[test]
fn the_records_a_label_or_a_text_restates_are_found() {
    let place = Place::new("gates-check");
    let label = place.ask("question", &["--check", "Share kerb meshes across cells", "Paint the harbour"]);
    assert!(label.stdout.contains("  DRY-D001 (decision) \"Kerbs share meshes across cells\"\nPaint the harbour\n  none:"), "{}", label.stdout);
    let text = place.ask("question", &["--check-text", "Paint the harbour green?"]);
    assert_eq!((text.code, text.stdout.as_str()), (0, "Paint the harbour green?\n  none: no decision clause shares enough words with this text\n"));
}

#[test]
fn a_brief_is_refused_with_the_tag_its_scores_give_and_registers_no_writer() {
    let place = Place::new("gates-agent");
    let brief = |tier: &str| json!({ "description": "[Sonnet 5.6] Fix the gate", "subagent_type": "implementer", "model": "sonnet",
        "prompt": format!("Fix the gate. [job: fix] [read-only: it only reads] [difficulty: {tier}; systems=2 root=area proof=numeric ref=yes coupling=own context=m]") }).to_string();
    let wrong = place.draft("agent", "wrong.json", &brief("automation"));
    assert_eq!((wrong.code, refusing(&wrong)), (REFUSED, vec!["dispatch-guard"]), "{}", wrong.stdout);
    assert!(wrong.stdout.contains("The tag in this brief says automation") && wrong.stdout.contains("  dispatch-difficulty: [difficulty: medium; "), "{}", wrong.stdout);
    // With no session on the machine a stand-in dates the call, and is gone afterwards.
    let unnamed = place.ask("agent", &["--draft", "wrong.json"]);
    assert_eq!((unnamed.code, &unnamed.stdout), (wrong.code, &wrong.stdout));
    assert_eq!(std::fs::read_dir(place.temp.path("state/dry-transcripts")).expect("the stand-in had a folder").count(), 0);
    let right = place.draft("agent", "right.json", &brief("medium"));
    assert!(!right.stdout.contains("dispatch-difficulty:"), "{}", right.stdout);
    assert!(!std::path::Path::new(&place.temp.path("holders")).exists(), "a dry run registered a writer");
}
