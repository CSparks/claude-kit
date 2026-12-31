//! What a `PermissionRequest` hook does to the questions Claude Code puts to the person, in a session of its own with a plugin
//! folder that is thrown away and stand-ins for the model, the hook and the person. No wiring of the kit names that event.
//! `cargo test -p hook-service --test permission_trial -- --ignored`.

mod machine;
mod stand_in;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use machine::Machine;
use serde_json::{json, Value};
use stand_in::{agent, claude, hooks, model, plugin, shell, Answer};

const REASON: &str = "refused for an agent by the hook";
const LONGEST: Duration = Duration::from_secs(60);
const PERSON_TAKES: Duration = Duration::from_secs(4);

/// What one session came to.
struct Told {
    /// The commands the person was asked about.
    questions: Vec<String>,
    /// Those of them taken back before the person answered.
    withdrawn: Vec<String>,
    /// The hook's events: the command, and whether an agent sent it.
    events: Vec<(String, bool)>,
    asked: String,
    made: Vec<String>,
}

fn command_of(input: &Value) -> String {
    input["command"].as_str().unwrap_or_default().to_string()
}

/// A session whose main thread and whose agent each want to make a folder. The person says yes to every question. `is_wired`:
/// the hook is there, and refuses what an agent asks.
fn run(is_wired: bool) -> Told {
    let machine = Machine::new();
    assert!(Command::new("git").args(["init", "-q", &machine.dir.path("repo")]).status().unwrap().success());
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = format!("http://127.0.0.1:{}/", listener.local_addr().unwrap().port());
    let posts = hooks(listener, |post| {
        let refusal = json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": { "behavior": "deny", "message": REASON } } });
        Answer::of(if post.body["agent_id"].is_string() { refusal } else { json!({}) })
    });
    let lines = json!([{ "hooks": [{ "type": "http", "url": address }] }]);
    let wiring = if is_wired { json!({ "hooks": { "PermissionRequest": lines } }) } else { json!({ "hooks": {} }) };
    let (port, turns) = model(vec![agent(), shell("mkdir main-made")], vec![shell("mkdir agent-made"), shell("echo agent-ran")]);

    let mut command = claude(&machine, &plugin(&machine, &wiring.to_string()), port, "Agent");
    command.args(["--permission-prompt-tool", "stdio"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().expect("claude is on the PATH");
    let mut input = child.stdin.take().unwrap();
    let output = BufReader::new(child.stdout.take().unwrap());
    let (ended, limit) = std::sync::mpsc::channel::<()>();
    let killer = std::thread::spawn(move || {
        let is_late = limit.recv_timeout(LONGEST).is_err();
        if is_late {
            let _ = child.kill();
        }
        let _ = child.wait();
        assert!(!is_late, "the session did not end");
    });
    writeln!(input, "{}", json!({ "type": "user", "message": { "role": "user", "content": "go" } })).unwrap();
    let (mut questions, mut withdrawn) = (Vec::new(), Vec::new());
    // The questions the person looks at, with the time of the answer.
    let mut open: Vec<(Value, Instant)> = Vec::new();
    let (read, rows) = std::sync::mpsc::channel::<Value>();
    std::thread::spawn(move || output.lines().map_while(Result::ok).filter_map(|line| serde_json::from_str(&line).ok()).try_for_each(|row| read.send(row)));
    let mut is_done = false;
    while !is_done || !open.is_empty() {
        match rows.recv_timeout(Duration::from_millis(50)) {
            Ok(row) if row["type"] == "control_request" && row["request"]["subtype"] == "can_use_tool" => {
                questions.push(command_of(&row["request"]["input"]));
                open.push((row, Instant::now() + PERSON_TAKES));
            }
            Ok(row) if row["type"] == "control_cancel_request" => {
                for (_, answer_at) in open.iter().filter(|(asked, _)| asked["request_id"] == row["request_id"]) {
                    println!("the question stood for {:?}", PERSON_TAKES.saturating_sub(answer_at.saturating_duration_since(Instant::now())));
                }
                withdrawn.extend(open.iter().filter(|(asked, _)| asked["request_id"] == row["request_id"]).map(|(asked, _)| command_of(&asked["request"]["input"])));
                open.retain(|(asked, _)| asked["request_id"] != row["request_id"]);
            }
            Ok(row) => is_done |= row["type"] == "result" && turns.lock().unwrap().iter().any(|asked| asked.to_string().contains("\"content\":\"agent-ran")),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        for (asked, _) in open.extract_if(.., |(_, at)| *at <= Instant::now()) {
            let yes = json!({ "behavior": "allow", "updatedInput": asked["request"]["input"] });
            writeln!(input, "{}", json!({ "type": "control_response", "response": { "subtype": "success", "request_id": asked["request_id"], "response": yes } })).unwrap();
        }
    }
    drop(input);
    let _ = ended.send(());
    killer.join().unwrap();

    let events = posts.lock().unwrap().iter().map(|post| (command_of(&post.body["tool_input"]), post.body["agent_id"].is_string())).collect();
    let asked = turns.lock().unwrap().iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
    let made = ["main-made", "agent-made"].iter().filter(|name| std::path::Path::new(&machine.dir.path(&format!("repo/{name}"))).exists()).map(|name| (*name).to_string()).collect();
    Told { questions, withdrawn, events, asked, made }
}

#[test]
#[ignore = "starts Claude Code"]
fn an_agents_question_is_taken_back_and_the_main_threads_stays() {
    let bare = run(false);
    println!("without the hook: asked {:?}, made {:?}", bare.questions, bare.made);
    let wired = run(true);
    println!("with the hook: asked {:?}, taken back {:?}, made {:?}, events {:?}, the agent read the reason: {}, it went on: {}", wired.questions, wired.withdrawn, wired.made, wired.events, wired.asked.contains(REASON), wired.asked.contains("\"content\":\"agent-ran"));
    assert_eq!(bare.questions.len(), 2);
    // Claude Code puts the question and asks the hook at once: the question is taken back when the hook has answered.
    assert_eq!(wired.withdrawn, ["mkdir agent-made"]);
    assert_eq!(wired.made, ["main-made"]);
    assert!(wired.asked.contains(REASON) && wired.asked.contains("\"content\":\"agent-ran"));
}
