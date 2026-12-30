//! The same requests to the JavaScript server and to this one, each over its own copy of one store: every answer and every
//! store file has to be the same. It goes with the JavaScript server.

mod common;

use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::{files, Client, Store};
use regex::Regex;
use serde_json::{json, Value};

const START: Duration = Duration::from_secs(30);
const LOOK: Duration = Duration::from_millis(100);

struct Old {
    child: Child,
    client: Client,
}

impl Drop for Old {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn old(store: &Store) -> Old {
    let kit = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    let port = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    let mut command = Command::new("node");
    command.arg(format!("{kit}/server/index.mjs")).envs(store.variables()).stdout(Stdio::null()).stderr(Stdio::null());
    command.envs([("KIT_SERVER_PORT", port.to_string()), ("KIT_WEB_CLAUDE_CHECK", "none".into()), ("KIT_WEB_IDLE_MS", "6000000".into())]);
    // It lists the project it is started in.
    command.current_dir(&store.base);
    let old = Old { child: command.spawn().unwrap(), client: Client { port } };
    let until = Instant::now() + START;
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(Instant::now() < until, "the JavaScript server did not start");
        sleep(LOOK);
    }
    old
}

/// An answer with what differs between two runs taken out: the folder, the process and the moment.
fn plain(store: &Store, text: &str) -> String {
    let escaped = |path: String| path.replace('\\', "\\\\");
    let base = store.path("");
    let text = text.replace(&escaped(base.clone()), "<base>").replace(&base, "<base>");
    let text = Regex::new(r"2026-12-3\d[T ]\d\d:\d\d(:\d\d(\.\d+)?Z?)?|20(2[7-9]|3\d)-\d\d-\d\d[T ]\d\d:\d\d(:\d\d(\.\d+)?Z?)?").unwrap().replace_all(&text, "<now>").into_owned();
    Regex::new(r"kit-web-parity-\d+-\d+").unwrap().replace_all(&text, "<store>").into_owned()
}

fn answer(store: &Store, client: &Client, (method, path, body): &(&str, String, Value)) -> (u16, Value) {
    let until = Instant::now() + START;
    loop {
        let sent = if *method == "GET" { client.get(path) } else { client.send(method, path, body) };
        // The JavaScript server answers so until its first read of the stores is done.
        if sent.status == 503 && Instant::now() < until {
            sleep(LOOK);
            continue;
        }
        let mut read: Value = serde_json::from_str(&plain(store, &sent.text)).unwrap_or(Value::String(sent.text));
        if let Some(meta) = read.get_mut("meta").and_then(Value::as_object_mut) {
            meta.remove("cachedAt");
            meta.remove("stale");
            // The JavaScript server counts the mentions of every project there, whichever were asked for.
            if path.starts_with("/api/mentions?") && path.contains("project=") {
                meta.clear();
            }
        }
        let refusal = &mut read["error"];
        if path.contains("/criteria/") && refusal["message"].is_string() {
            // The command's wording, which counts from 1.
            refusal["message"] = Value::Null;
        }
        return (sent.status, read);
    }
}

fn requests() -> Vec<(&'static str, String, Value)> {
    let mut all: Vec<(&str, String, Value)> = Vec::new();
    let reads = || {
        let tickets = ["TST-T001", "TST-T002", "TST-T003", "TST-T005", "TST-T006", "TST-T007", "TST-T008", "TST-T999"].map(|id| format!("/api/projects/TST/tickets/{id}?agent=claude"));
        let others = [
            "/api/projects", "/api/waiting", "/api/mentions", "/api/mentions?agent=claude", "/api/mentions?agent=BOB&project=TST", "/api/mentions?project=NOPE", "/api/me",
            "/api/projects/TST/tickets", "/api/projects/tst/tickets?status=doing", "/api/projects/TST/tickets?closedWithinHours=24", "/api/projects/TST/tickets?closedWithinHours=24&status=done",
            "/api/projects/TST/tickets?closedWithinHours=0", "/api/projects/TST/questions", "/api/projects/TST/decisions", "/api/projects/TST/inbox", "/api/projects/TST/notes",
            "/api/projects/AWY/tickets", "/api/projects/AWY/tickets/AWY-T001", "/api/projects/ZZZ/tickets", "/api/projects/TST/nothing", "/api/nothing",
            "/api/questions", "/api/questions/counts", "/api/questions?status=all&page=2", "/api/questions?status=unseen", "/api/questions?q=lane&pageSize=10", "/api/questions?status=x",
            "/api/questions?project=beta-works&project=gamma-lab&status=all&page=99&pageSize=50",
        ];
        others.map(str::to_string).into_iter().chain(tickets).map(|path| ("GET", path, Value::Null)).collect::<Vec<_>>()
    };
    let on = |id: &str, act: &str| format!("/api/projects/TST/tickets/{id}/{act}");
    let long = format!("{} @bob\nsecond line", "a long comment ".repeat(20));
    all.extend(reads());
    all.extend([
        ("POST", on("TST-T001", "comments"), json!({ "text": "please review @bob and @claude-two", "author": "claude" })),
        ("POST", on("TST-T001", "comments"), json!({ "text": long })),
        ("POST", on("TST-T001", "comments"), json!({ "text": "" })),
        ("POST", on("TST-T001", "status"), json!({ "status": "done" })),
        ("POST", on("TST-T001", "status"), json!({ "status": "todo" })),
        ("POST", on("TST-T001", "status"), json!({ "status": "todo", "comment": "try again" })),
        ("POST", on("TST-T001", "status"), json!({ "status": "nowhere" })),
        ("POST", on("TST-T001", "status"), json!({ "status": "" })),
        ("POST", on("TST-T001", "status"), json!({ "status": "superseded" })),
        ("POST", on("TST-T002", "status"), json!({ "status": "review" })),
        ("POST", on("TST-T003", "status"), json!({ "status": "review", "agent": "claude", "comment": { "text": "ready" } })),
        ("POST", on("TST-T003", "status"), json!({ "status": "doing", "comment": "@claude not yet" })),
        ("POST", on("TST-T005", "status"), json!({ "status": "todo", "comment": "again" })),
        ("POST", on("TST-T999", "status"), json!({ "status": "review" })),
        ("POST", on("TST-T002", "criteria/0/tick"), json!({ "note": "seen by hand" })),
        ("POST", on("TST-T002", "criteria/0/tick"), json!({})),
        ("POST", on("TST-T002", "criteria/0/untick"), json!({})),
        ("POST", on("TST-T002", "criteria/7/tick"), json!({})),
        ("POST", on("TST-T002", "criteria/x/tick"), json!({})),
        ("POST", on("TST-T002", "criteria"), json!({ "text": " added " })),
        ("POST", on("TST-T002", "criteria"), json!({ "text": "a\nb" })),
        ("POST", "/api/projects/TST/tickets".into(), json!({ "type": "feature", "title": "Made from: the \"page\"", "description": "Why.\n\n## Acceptance Criteria\n- [ ] it works" })),
        ("POST", "/api/projects/TST/tickets".into(), json!({ "type": "question", "title": "x" })),
        ("POST", "/api/projects/TST/tickets".into(), json!({ "type": "feature", "title": "x", "priority": "urgent" })),
        ("POST", "/api/projects/TST/tickets".into(), json!({ "type": "feature" })),
        ("POST", "/api/projects/AWY/tickets".into(), json!({ "type": "feature", "title": "x" })),
        ("PATCH", "/api/projects/TST".into(), json!({ "displayName": " A \"Quoted\" \\ Name " })),
        ("PATCH", "/api/projects/TST".into(), json!({ "displayName": "a\nb" })),
        ("PATCH", "/api/projects/AWY".into(), json!({ "displayName": "Away again" })),
        ("POST", "/api/mentions/ack".into(), json!({ "projectKey": "TST", "ref": "TST-T001#1", "agent": "bob" })),
        ("POST", "/api/mentions/ack".into(), json!({ "projectKey": "TST", "ref": "TST-T001#1", "agent": "bob" })),
        ("POST", "/api/mentions/ack".into(), json!({ "projectKey": "TST", "ref": "TST-T001#9", "agent": "bob" })),
        ("POST", "/api/mentions/ack".into(), json!({ "projectKey": "TST" })),
        ("POST", "/api/mentions/ack-all".into(), json!({ "agent": "claude", "project": "TST" })),
        ("POST", "/api/questions/seen".into(), json!({ "upTo": "2026-12-08T03:20:00.000Z" })),
        ("POST", "/api/questions/seen".into(), json!({ "upTo": "x" })),
    ]);
    all.extend(reads());
    all
}

#[test]
fn both_servers_answer_the_same_and_write_the_same() {
    let (left, right) = (Store::new("parity"), Store::new("parity"));
    let (old, new) = (old(&left), right.serve());
    let mut differing = Vec::new();
    for request in requests() {
        let (said, says) = (answer(&left, &old.client, &request), answer(&right, &new.client, &request));
        if said != says {
            differing.push(format!("{} {} {}\n  old {} {}\n  new {} {}", request.0, request.1, request.2, said.0, said.1, says.0, says.1));
        }
    }
    // The remark above a project's name says what is so now.
    let remark = Regex::new(r"(?m)^# (Human tab title|The project's name in).*\n").unwrap();
    let bare = |text: String| remark.replace(&text, "").into_owned();
    for folder in ["repos", "data", "home/claude-kit-asked"] {
        let (was, is) = (files(&left.base.join(folder)), files(&right.base.join(folder)));
        let names = |files: &[(String, String)]| files.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&was), names(&is));
        for ((name, was), (_, is)) in was.iter().zip(&is) {
            let (was, is) = (bare(plain(&left, was)), bare(plain(&right, is)));
            if was != is {
                differing.push(format!("file {name}\n--- old\n{was}\n--- new\n{is}"));
            }
        }
    }
    assert!(differing.is_empty(), "{} differ:\n{}", differing.len(), differing.join("\n\n"));
}
