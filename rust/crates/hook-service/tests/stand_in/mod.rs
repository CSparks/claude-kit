//! The real Claude Code in a session of its own, with stand-ins that listen on this machine only: one for the model, and one
//! for whatever a hook line of type `http` posts to.
#![allow(dead_code)]

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::machine::{kit_root, Machine};

const LIMIT: Duration = Duration::from_secs(100);
/// What the calling session set, which would lead this one to it.
const OF_THE_CALLER: [&str; 6] =
    ["CLAUDECODE", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_PLUGIN_ROOT", "CLAUDE_KIT_LIVE", "ANTHROPIC_AUTH_TOKEN"];
/// The task of the agent the model starts, by which its requests are known from the main thread's.
pub const AGENT_TASK: &str = "the-agent-task";

/// One request as it came in.
#[derive(Clone, Debug, Default)]
pub struct Post {
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

impl Post {
    pub fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)).map_or("", |(_, value)| value)
    }
}

fn read(stream: &TcpStream) -> Option<Post> {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let mut post = Post { path: first.split_whitespace().nth(1)?.to_string(), ..Post::default() };
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let Some((name, value)) = line.trim().split_once(':') else { break };
        post.headers.push((name.to_string(), value.trim().to_string()));
    }
    let mut body = vec![0; post.header("content-length").parse().unwrap_or(0)];
    reader.read_exact(&mut body).ok()?;
    post.body = serde_json::from_slice(&body).unwrap_or_default();
    Some(post)
}

fn write(mut stream: TcpStream, status: u16, kind: &str, text: &str) {
    let _ = write!(stream, "HTTP/1.1 {status} -\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}", text.len());
}

/// What a hook line's address answers.
pub struct Answer {
    pub status: u16,
    pub text: String,
    pub after: Duration,
}

impl Answer {
    pub fn of(text: impl ToString) -> Answer {
        Answer { status: 200, text: text.to_string(), after: Duration::ZERO }
    }
}

/// Answers on `listener` and keeps every request.
pub fn hooks(listener: TcpListener, answer: impl Fn(&Post) -> Answer + Send + Sync + 'static) -> Arc<Mutex<Vec<Post>>> {
    let posts = Arc::new(Mutex::new(Vec::new()));
    let (kept, answer) = (Arc::clone(&posts), Arc::new(answer));
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (kept, answer) = (Arc::clone(&kept), Arc::clone(&answer));
            thread::spawn(move || {
                let Some(post) = read(&stream) else { return };
                let said = answer(&post);
                kept.lock().unwrap().push(post);
                thread::sleep(said.after);
                write(stream, said.status, "application/json", &said.text);
            });
        }
    });
    posts
}

/// A tool the model asks for.
pub type Asked = (&'static str, Value);

pub fn shell(command: &str) -> Asked {
    ("Bash", json!({ "command": command, "description": "trial" }))
}

pub fn agent() -> Asked {
    let task = format!("{AGENT_TASK} [read-only: a look at one file] [job: research] [difficulty: medium; systems=2 root=area proof=numeric ref=yes coupling=own context=m]");
    ("Agent", json!({ "description": "[Sonnet 5.6] trial", "prompt": task, "subagent_type": "general-purpose", "model": "sonnet" }))
}

fn stream_of(events: &[Value]) -> String {
    events.iter().map(|event| format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap())).collect()
}

fn turn(id: usize, asked: Option<&Asked>) -> String {
    let (block, delta, stop) = match asked {
        Some((tool, input)) => (
            json!({ "type": "tool_use", "id": format!("toolu_{id}"), "name": tool, "input": {} }),
            json!({ "type": "input_json_delta", "partial_json": input.to_string() }),
            "tool_use",
        ),
        None => (json!({ "type": "text", "text": "" }), json!({ "type": "text_delta", "text": "done" }), "end_turn"),
    };
    let message = json!({ "id": format!("m{id}"), "type": "message", "role": "assistant", "model": "trial", "content": [], "stop_reason": null, "usage": { "input_tokens": 1, "output_tokens": 1 } });
    stream_of(&[
        json!({ "type": "message_start", "message": message }),
        json!({ "type": "content_block_start", "index": 0, "content_block": block }),
        json!({ "type": "content_block_delta", "index": 0, "delta": delta }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "message_delta", "delta": { "stop_reason": stop }, "usage": { "output_tokens": 1 } }),
        json!({ "type": "message_stop" }),
    ])
}

/// The stand-in for the model, which asks for the `calls` in turn and has its agent ask for `of_agent`. Gives its port and the
/// messages of each request that may use tools.
pub fn model(calls: Vec<Asked>, of_agent: Vec<Asked>) -> (u16, Arc<Mutex<Vec<Value>>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let turns = Arc::new(Mutex::new(Vec::<Value>::new()));
    let kept = Arc::clone(&turns);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let Some(post) = read(&stream) else { continue };
            if post.path.contains("count_tokens") || !post.path.contains("/v1/messages") {
                write(stream, 200, "application/json", &json!({ "input_tokens": 1 }).to_string());
                continue;
            }
            let messages = &post.body["messages"];
            let has_shell = post.body["tools"].as_array().is_some_and(|tools| tools.iter().any(|tool| tool["name"] == "Bash"));
            let mut turns = kept.lock().unwrap();
            let script = if messages[0].to_string().contains(AGENT_TASK) { &of_agent } else { &calls };
            let done = messages.to_string().matches(r#""type":"tool_result""#).count();
            let is_summary = messages.as_array().and_then(|all| all.last()).is_some_and(|last| last.to_string().contains("detailed summary"));
            let next = script.get(done).filter(|_| has_shell && !is_summary);
            if has_shell {
                turns.push(messages.clone());
            }
            write(stream, 200, "text/event-stream", &turn(turns.len() * 100 + done, next));
        }
    });
    (port, turns)
}

/// The plugin's folder as a checkout has it, with the wiring under trial.
pub fn plugin(machine: &Machine, wiring: &str) -> String {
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

/// The session itself, whose prompts come on its standard input, one JSON value a line. `allowed`: the tools it asks nobody for.
pub fn claude(machine: &Machine, plugin: &str, model: u16, allowed: &str) -> Command {
    let mut command = Command::new("claude");
    command.args(["-p", "--input-format", "stream-json", "--plugin-dir", plugin, "--setting-sources", "user", "--strict-mcp-config"]);
    command.args(["--allowedTools", allowed, "--output-format", "stream-json", "--verbose", "--include-hook-events"]);
    command.args(["--debug-file", &machine.dir.path("debug.txt")]);
    command.env_clear().envs(machine.env().iter());
    command.envs(machine.session("trial").as_object().unwrap().iter().map(|(name, value)| (name, value.as_str().unwrap())));
    for name in OF_THE_CALLER {
        command.env_remove(name);
    }
    command.env("ANTHROPIC_BASE_URL", format!("http://127.0.0.1:{model}")).env("ANTHROPIC_API_KEY", "trial");
    command.env("CLAUDE_CONFIG_DIR", machine.dir.path("settings")).env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1");
    command.env("CLAUDE_KIT_RUNTIME", machine.dir.path("runtime")).current_dir(machine.dir.path("repo"));
    command
}

/// Runs one session that gets the `prompts` in turn, and gives what it printed, one JSON value a line.
pub fn session(machine: &Machine, plugin: &str, model: u16, prompts: &[&str], more: &[(&str, &str)]) -> Vec<Value> {
    let printed = machine.dir.path("printed.jsonl");
    let mut command = claude(machine, plugin, model, "Bash,Agent");
    command.envs(more.iter().copied());
    let mut child = command.stdin(Stdio::piped()).stdout(File::create(&printed).unwrap()).stderr(Stdio::null()).spawn().expect("claude is on the PATH");
    let mut input = child.stdin.take().unwrap();
    for prompt in prompts {
        let message = json!({ "type": "user", "message": { "role": "user", "content": prompt } });
        writeln!(input, "{message}").unwrap();
    }
    drop(input);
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
