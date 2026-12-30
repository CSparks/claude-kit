//! Two projects and a question log in a folder of their own, a server over them, and a client that sends what it is told.
#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use kit_base::Env;
use kit_store::cache::fill::{hydrate, Wanted};
use kit_web::{Settings, Web};
use serde_json::{json, Value};

const WAIT: Duration = Duration::from_secs(20);
pub const PAGE: &str = "<!doctype html><title>kit page</title><div id=\"root\"></div>";
const CONFIG: &str = "classifications:\n  feature: { routes_to: backlog }\n  question: { routes_to: questions }\nstatuses:\n  flow: [todo, doing, review, done]\n  \
                      human_only: [done]\n  off_board: [superseded]\nuat:\n  default: required\nhistory:\n  archive_done_to: tickets/archive\nids:\n  key: \"TST\"\n  prefix: \"TST-T\"\n  pad: 3\n";

fn ticket(id: &str, status: &str, criteria: &str, notes: &str, history: &str) -> String {
    format!(
        "---\nid: {id}\ntitle: seed {id}\ntype: feature\nstatus: {status}\npriority: high\nmilestone: M1\nlinks: []\nupdated: 2026-07-2{}\n---\n\n## Description\nSeed for {id}.\n\n\
         ## Acceptance Criteria\n{criteria}\n\n## Notes\n{notes}\n\n## History\n- [2026-07-23 10:00] (created) feature — seed {id}\n{history}",
        id.len()
    )
}

pub struct Store {
    pub base: PathBuf,
}

impl Store {
    pub fn new(name: &str) -> Store {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let base = std::env::temp_dir().join(format!("kit-web-{name}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let store = Store { base };
        store.write("repos/fixture-proj/.ai/config.yml", CONFIG);
        let cut = "This title was cut in the middle of a word when it was long, as old ones were, and says no more than the text does un";
        let whole = format!("{cut}til its end. And then more.");
        let tickets = [
            ("tickets/TST-T001-seed.md", ticket("TST-T001", "doing", "- [x] first criterion\n- [ ] second criterion", "a note.", "")),
            ("tickets/TST-T002-seed.md", ticket("TST-T002", "doing", "- [ ] only criterion", "no proof here.", "")),
            ("tickets/TST-T003-seed.md", ticket("TST-T003", "doing", "- [ ] verified", "verified via scripts/sample.test.mjs — suite green.", "")),
            ("tickets/TST-T005-landed.md", ticket("TST-T005", "doing", "- [ ] x", "progress so far.", "- [2026-01-02 10:00] (landed) abc1234 first slice\n")),
            ("tickets/TST-T006-cut.md", ticket("TST-T006", "review", "- [ ] x", "", "").replace("seed TST-T006", cut).replace("Seed for TST-T006.", &whole)),
            ("tickets/archive/TST-T007-old.md", ticket("TST-T007", "done", "- [x] x", "", "- [2026-01-02 12:30] (status) review → done\n")),
            ("questions/TST-Q001-q.md", "---\nid: TST-Q001\ntitle: a question\nstatus: open\n---\n".to_string()),
            ("decisions/TST-D001-d.md", "---\nid: TST-D001\ntitle: a decision\ndate: 2026-07-23\n---\n".to_string()),
            ("inbox/2026-07-23-1000-a-cap.md", "(bug) something to triage\n".to_string()),
            ("SESSION.md", "# State\n- fine\n\n## Needs you\n- look at the page\n  and its colours\n- say yes\n".to_string()),
        ];
        for (file, text) in tickets {
            store.write(&format!("repos/fixture-proj/.ai/{file}"), &text);
        }
        store.write("data/projects/away-notes/config.yml", "ids:\n  key: \"AWY\"\n  prefix: \"AWY-T\"\n  pad: 3\ndisplay_name: \"Away \\\"Notes\\\"\"\n");
        store.write("data/projects/away-notes/tickets/AWY-T001-r.md", "---\nid: AWY-T001\ntitle: waiting item\nstatus: review\n---\n\n## History\n- [2026-07-20 09:00] (comment) @claude: ping @ann from afar\n");
        let registry = json!({ "dataRoot": store.path("data"), "user": "ann", "projects": { "fixture-proj": store.path("repos/fixture-proj") } });
        store.write("registry.json", &registry.to_string());
        let asked = |id: &str, at: &str, project: &str, words: &str| json!({ "t": "asked", "id": id, "at": at, "project": project, "session": "s1", "key": id, "words": words, "message": words, "source": "prompt" });
        let answered = |id: &str, at: &str, text: &str| json!({ "t": "answered", "id": id, "at": at, "session": "cli", "text": text });
        let mut log = vec![
            asked("qa-open", "2026-12-08T04:00:00.000Z", "fixture-proj", "Why does <script>x()</script> run?"),
            asked("qa-seen", "2026-12-08T03:00:00.000Z", "fixture-proj", "Is the cache cold?"),
            asked("qa-new", "2026-12-08T03:30:00.000Z", "beta-works", "Where did the lane go?"),
            asked("qa-gone", "2026-12-08T02:30:00.000Z", "beta-works", "Never mind"),
            answered("qa-seen", "2026-12-08T03:10:00.000Z", "Yes, <b>cold</b>."),
            answered("qa-new", "2026-12-08T03:40:00.000Z", "Behind the bend."),
            json!({ "t": "dismissed", "id": "qa-gone", "at": "2026-12-08T02:40:00.000Z", "reason": "moot" }),
        ];
        log.extend((0..60).map(|at| asked(&format!("qa-{at}"), &format!("2026-11-01T00:{at:02}:00.000Z"), "gamma-lab", &format!("Question {at}?"))));
        store.write("home/claude-kit-asked/events.jsonl", &log.iter().map(|line| format!("{line}\n")).collect::<String>());
        store.write("page/index.html", PAGE);
        store.write("page/assets/app.js", "run()");
        store.write("secret.txt", "not for the page");
        store
    }

    pub fn path(&self, inside: &str) -> String {
        self.base.join(inside).to_string_lossy().replace('/', std::path::MAIN_SEPARATOR_STR)
    }

    pub fn write(&self, file: &str, text: &str) {
        let path = self.base.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn read(&self, file: &str) -> String {
        fs::read_to_string(self.base.join(file)).unwrap()
    }

    pub fn ticket(&self, id: &str) -> String {
        self.read(&format!("repos/fixture-proj/.ai/tickets/{id}-seed.md"))
    }

    pub fn variables(&self) -> Vec<(&'static str, String)> {
        vec![
            ("CLAUDE_HOME", self.path("home")),
            ("CLAUDE_KIT_REGISTRY", self.path("registry.json")),
            ("CLAUDE_KIT_DB", self.path("cache/workflow.db")),
            ("CLAUDE_PLUGIN_ROOT", self.path("plugin")),
            ("KIT_API_AUTOCOMMIT", "0".into()),
            ("KIT_USER", String::new()),
            ("KIT_AGENT", String::new()),
            ("CLAUDE_AGENT", String::new()),
        ]
    }

    pub fn env(&self) -> Env {
        let mut env = Env::from_process();
        for (name, value) in self.variables() {
            env.set(name, &value);
        }
        env
    }

    pub fn serve(&self) -> Served {
        self.fill();
        self.serve_unfilled()
    }

    /// Reads the stores into the database.
    pub fn fill(&self) {
        fs::create_dir_all(self.base.join("kit")).unwrap();
        hydrate(&self.env(), &self.path("kit"), &Wanted::default()).unwrap();
    }

    pub fn serve_unfilled(&self) -> Served {
        let (env, kit_root) = (self.env(), self.path("kit"));
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let web = Web::start(Settings { env, kit_root, page: Some(self.path("page")), started_at: "2026-12-30T00:00:00.000Z".into() }, listener).unwrap();
        Served { client: Client { port }, web }
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

pub struct Served {
    pub client: Client,
    pub web: Arc<Web>,
}

pub struct Answer {
    pub status: u16,
    /// The head of the answer in lower case.
    pub head: String,
    pub text: String,
}

impl Answer {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_else(|_| panic!("no JSON: {}", self.text))
    }

    pub fn data(&self) -> Value {
        assert!(self.status < 300, "{}: {}", self.status, self.text);
        self.json()["data"].clone()
    }

    pub fn refused(&self) -> (u16, String) {
        (self.status, self.json()["error"]["code"].as_str().unwrap_or_default().to_string())
    }
}

pub struct Client {
    pub port: u16,
}

impl Client {
    /// One request with these headers and no other but the length of the body.
    pub fn raw(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Answer {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        let headers: String = headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
        let length = if body.is_empty() { String::new() } else { format!("content-length: {}\r\n", body.len()) };
        write!(stream, "{method} {path} HTTP/1.1\r\n{headers}{length}connection: close\r\n\r\n{body}").unwrap();
        let mut bytes = Vec::new();
        let read = stream.read_to_end(&mut bytes);
        assert!(read.is_ok(), "{method} {path} {body}: {read:?} after {}", String::from_utf8_lossy(&bytes));
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let (head, text) = text.split_once("\r\n\r\n").unwrap();
        Answer { status: head[9..12].parse().unwrap(), head: head.to_lowercase(), text: text.to_string() }
    }

    pub fn host(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    pub fn get(&self, path: &str) -> Answer {
        self.raw("GET", path, &[("host", &self.host())], "")
    }

    pub fn send(&self, method: &str, path: &str, body: &Value) -> Answer {
        self.raw(method, path, &[("host", &self.host()), ("content-type", "application/json")], &body.to_string())
    }

    pub fn post(&self, path: &str, body: Value) -> Answer {
        self.send("POST", path, &body)
    }

    pub fn open(&self, path: &str) -> TcpStream {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nhost: {}\r\n\r\n", self.host()).unwrap();
        stream
    }
}

/// Every file under `folder` with its text, by its path inside.
pub fn files(folder: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(dir) = open.pop() {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                open.push(path);
            } else {
                found.push((path.strip_prefix(folder).unwrap().to_string_lossy().replace('\\', "/"), String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned()));
            }
        }
    }
    found.sort();
    found
}
