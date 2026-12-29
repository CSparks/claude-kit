//! `wiring/claude.json` in a session of its own: the real Claude Code, laid out as on a machine that runs the kit (the plugin's
//! folder is a checkout, which holds no program; a published copy holds them), with a stand-in for the model that listens on
//! this machine only. When all of it holds, the wiring is noted as proved, and the live-wiring check lets it into
//! `hooks/hooks.json`. It needs `claude` on the PATH: `cargo test -p hook-service --test claude_trial -- --ignored`.
//!
//! A headless session never reads the file again, so what a session already running does with the new lines is not shown.

mod machine;

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use hook_live_wiring::PROVED;
use machine::{kit_root, Machine, PROGRAM};
use serde_json::{json, Value};

const CLIENT: &str = env!("CARGO_BIN_EXE_kit-hook");
const EXE: &str = std::env::consts::EXE_SUFFIX;
const LIMIT: Duration = Duration::from_secs(100);
/// The shell calls the model asks for in turn. The first has to be refused.
const CALLS: [&str; 2] = ["git checkout -b other", "echo it-ran"];
/// What the calling session set, which would lead the trial to it.
const OF_THE_CALLER: [&str; 6] =
    ["CLAUDECODE", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_PLUGIN_ROOT", "CLAUDE_KIT_LIVE", "ANTHROPIC_AUTH_TOKEN"];

fn request(stream: &TcpStream) -> Option<(String, Value)> {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let Some((name, value)) = line.trim().split_once(':') else { break };
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().ok()?;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some((first, serde_json::from_slice(&body).unwrap_or_default()))
}

fn stream_of(events: &[Value]) -> String {
    events.iter().map(|event| format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap())).collect()
}

/// The model's next turn: the call at `at`, or the end.
fn turn(at: usize) -> String {
    let command = CALLS.get(at);
    let (block, delta, stop) = match command {
        Some(command) => (
            json!({ "type": "tool_use", "id": format!("toolu_{at}"), "name": "Bash", "input": {} }),
            json!({ "type": "input_json_delta", "partial_json": json!({ "command": command, "description": "trial" }).to_string() }),
            "tool_use",
        ),
        None => (json!({ "type": "text", "text": "" }), json!({ "type": "text_delta", "text": "done" }), "end_turn"),
    };
    let message = json!({ "id": format!("m{at}"), "type": "message", "role": "assistant", "model": "trial", "content": [], "stop_reason": null, "usage": { "input_tokens": 1, "output_tokens": 1 } });
    stream_of(&[
        json!({ "type": "message_start", "message": message }),
        json!({ "type": "content_block_start", "index": 0, "content_block": block }),
        json!({ "type": "content_block_delta", "index": 0, "delta": delta }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "message_delta", "delta": { "stop_reason": stop }, "usage": { "output_tokens": 1 } }),
        json!({ "type": "message_stop" }),
    ])
}

/// The stand-in's port, and the messages of each turn it was asked for.
fn model() -> (u16, Arc<Mutex<Vec<Value>>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let turns = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&turns);
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let Some((first, body)) = request(&stream) else { continue };
            let has_shell = body["tools"].as_array().is_some_and(|tools| tools.iter().any(|tool| tool["name"] == "Bash"));
            let (kind, text) = if first.contains("count_tokens") || !first.contains("/v1/messages") {
                ("application/json", json!({ "input_tokens": 1 }).to_string())
            } else if has_shell {
                let mut turns = kept.lock().unwrap();
                turns.push(body["messages"].clone());
                ("text/event-stream", turn(turns.len() - 1))
            } else {
                ("text/event-stream", turn(CALLS.len()))
            };
            let _ = write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}", text.len());
        }
    });
    (port, turns)
}

/// The plugin's folder as a checkout has it, with the wiring under trial.
fn plugin(machine: &Machine, wiring: &str) -> String {
    let kit = kit_root();
    for folder in [".claude-plugin", "bin"] {
        fs::create_dir_all(machine.dir.path(&format!("plugin/{folder}"))).unwrap();
        for entry in fs::read_dir(format!("{kit}/{folder}")).unwrap().flatten().filter(|entry| entry.path().is_file()) {
            fs::copy(entry.path(), machine.dir.path(&format!("plugin/{folder}/{}", entry.file_name().to_string_lossy()))).unwrap();
        }
    }
    machine.dir.write("plugin/hooks/hooks.json", wiring);
    machine.dir.path("plugin")
}

/// What the session printed, one JSON value a line.
fn session(machine: &Machine, plugin: &str, port: u16) -> Vec<Value> {
    let printed = machine.dir.path("printed.jsonl");
    let mut command = Command::new("claude");
    command.args(["-p", "go", "--plugin-dir", plugin, "--setting-sources", "user", "--strict-mcp-config", "--allowedTools", "Bash"]);
    command.args(["--output-format", "stream-json", "--verbose", "--include-hook-events"]);
    command.env_clear().envs(machine.env().iter());
    command.envs(machine.session("trial").as_object().unwrap().iter().map(|(name, value)| (name, value.as_str().unwrap())));
    for name in OF_THE_CALLER {
        command.env_remove(name);
    }
    command.env("ANTHROPIC_BASE_URL", format!("http://127.0.0.1:{port}")).env("ANTHROPIC_API_KEY", "trial");
    command.env("CLAUDE_CONFIG_DIR", machine.dir.path("settings")).env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1");
    command.env("CLAUDE_KIT_RUNTIME", machine.dir.path("runtime")).current_dir(machine.dir.path("repo"));
    let mut child = command.stdin(Stdio::null()).stdout(File::create(&printed).unwrap()).stderr(Stdio::null()).spawn().expect("claude is on the PATH");
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > LIMIT {
            let _ = child.kill();
            panic!("the session did not end: {}", fs::read_to_string(&printed).unwrap());
        }
        thread::sleep(Duration::from_millis(50));
    }
    fs::read_to_string(&printed).unwrap().lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
}

fn candidate() -> String {
    fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/wiring/claude.json")).unwrap()
}

/// Fails unless a session on the wiring `make` gives, told the published copy's folder, is judged from its start to its end.
fn judge(make: impl Fn(&str) -> String) {
    let machine = Machine::new().with("KIT_HOOKS_IDLE_MS", "60000").with("KIT_HOOKS_GONE_MS", "30000");
    let (service, client) = (format!("hook-service{EXE}"), format!("kit-hook{EXE}"));
    let published = machine.publish("runtime/current", &[(&service, &fs::read(PROGRAM).unwrap()), (&client, &fs::read(CLIENT).unwrap())]);
    #[cfg(unix)]
    for name in [&service, &client] {
        fs::set_permissions(format!("{published}/bin/{name}"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }
    assert!(Command::new("git").args(["init", "-q", &machine.dir.path("repo")]).status().unwrap().success());
    let (port, turns) = model();
    let printed = session(&machine, &plugin(&machine, &make(&published)), port);

    let failed = printed.iter().find(|line| line["subtype"] == "hook_response" && line["outcome"] == "error" && line["exit_code"] != 0);
    assert!(failed.is_none(), "a hook line failed: {}", failed.unwrap());
    let turns = turns.lock().unwrap();
    assert_eq!(turns.len(), CALLS.len() + 1, "{printed:?}");
    let last = turns.last().unwrap().to_string();
    assert!(turns[0].to_string().contains("STANDING RULES"), "the start text did not arrive: {}", turns[0]);
    assert!(last.contains("BLOCKED: a second branch"), "the branch was not refused: {last}");
    assert!(last.contains("\"it-ran"), "an ordinary call did not run: {last}");
}

#[test]
#[ignore = "starts Claude Code: run it by name before the wiring goes live"]
fn the_wiring_judges_a_real_session() {
    let proved = format!("{}/{PROVED}", kit_root());
    let _ = fs::remove_file(&proved);
    judge(|_| candidate());
    fs::write(&proved, candidate()).unwrap();
}

/// The trial itself can pass: the same lines, each naming the program where it is.
#[test]
#[ignore = "starts Claude Code"]
fn lines_that_find_their_program_pass_the_trial() {
    judge(|published| candidate().replace("${CLAUDE_PLUGIN_ROOT}", &published.replace('\\', "/")));
}
