//! The same lines through the JavaScript commands and through this library, each on machine folders of its own: the same
//! output, error text, exit code and files. `the_machines_own_records_read_alike` asks both about the real records and
//! changes nothing.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;

use hook_claims_release_gate::done_call::{record, Caller};
use hook_claims_release_gate::stamp::{issue_stamp, STAMP_ENV};
use hook_core::testing::TempDir;
use kit_base::clock::Clock;
use kit_base::paths::git_root;
use kit_base::Env;
use kit_store::checkout_holder::{holders_dir, Beat, Claim, Holders};
use kit_store::command::{Answer, Call};
use regex::Regex;

type Run = fn(&Call) -> Option<Answer>;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const COMMANDS: [(&str, Run); 3] = [("asked", kit_records::asked::run), ("claims", kit_records::claims::run), ("gate-strictness", kit_records::gate_strictness::run)];
const MINUTE: i64 = 60_000;
const DEAD: &str = "a37b9acc2334bdbcb";
const BUSY: &str = "a37b9acc99999bbbb";
const OTHER: &str = "a99999992334bdbcb";

/// What differs between two runs: folders, ids, times and hashes.
static OWN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"kit-records-\d+-\d+|qa-[0-9a-z]+|\d{4}-\d\d-\d\d[T ]\d\d:\d\d(:\d\d(\.\d+)?Z?)?|\b\d{13}\b|[0-9a-f]{12,}").expect("a pattern"));

fn now() -> i64 {
    Clock::system().now_ms
}

fn words(line: &[&str]) -> Vec<String> {
    line.iter().map(|word| (*word).to_string()).collect()
}

fn node(script: &str, args: &[String], cwd: &str, env: &Env) -> Answer {
    let script = format!("{KIT}/scripts/{script}.mjs");
    let done = Command::new("node").arg(script).args(args).current_dir(cwd).env_clear().envs(env.iter()).output().expect("node starts");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    Answer { stdout: text(&done.stdout), stderr: text(&done.stderr), code: done.status.code().unwrap_or(-1) }
}

fn rust(command: &str, args: &[String], cwd: &str, env: &Env) -> Answer {
    let (_, run) = COMMANDS.iter().find(|(known, _)| *known == command).expect("a known command");
    run(&Call::new(args.to_vec(), cwd.to_string(), env.clone(), KIT.to_string(), now())).expect("it answers every line")
}

/// One copy of the machine folders and of a repo with a store.
struct Side {
    dir: TempDir,
    env: Env,
    answers: fn(&str, &[String], &str, &Env) -> Answer,
}

impl Side {
    fn new(answers: fn(&str, &[String], &str, &Env) -> Answer) -> Side {
        let dir = TempDir::new("records");
        dir.write("repo/.ai/agents.jsonl", "");
        dir.write("repo/src/a.rs", "fn a() {}\n");
        assert!(Command::new("git").args(["init", "-q"]).current_dir(dir.path("repo")).status().expect("git starts").success());
        let mut env = Env::from_process();
        for (name, value) in [
            ("CLAUDE_HOME", dir.path("home")),
            ("CLAUDE_KIT_HOLDERS_DIR", dir.path("holders")),
            ("CLAUDE_KIT_TURN_STATE", dir.path("turns")),
            ("CLAUDE_KIT_REGISTRY", dir.write("registry.json", "{}")),
            ("CLAUDE_KIT_REPO", dir.path("none")),
            ("CLAUDE_SESSION_ID", String::new()),
            ("CLAUDE_CODE_SESSION_ID", "session-7".to_string()),
            ("CLAUDE_KIT_REAP_STAMP_DIR", String::new()),
            (STAMP_ENV, String::new()),
        ] {
            env.set(name, &value);
        }
        Side { dir, env, answers }
    }

    fn repo(&self) -> String {
        self.dir.path("repo")
    }

    /// The text without what is this copy's own.
    fn plain(&self, text: &str) -> String {
        let root = self.dir.path("");
        let root = root.trim_end_matches(['/', '\\']);
        let forms = [root.replace('\\', "\\\\"), root.to_string(), root.replace('\\', "/")];
        let text = forms.iter().fold(text.to_string(), |text, form| text.replace(form.as_str(), "<dir>"));
        OWN.replace_all(&text, "<own>").into_owned()
    }

    /// `{0}` in a word is the id of the first question on record.
    fn filled(&self, line: &[String]) -> Vec<String> {
        let events = fs::read_to_string(self.dir.path("home/claude-kit-asked/events.jsonl")).unwrap_or_default();
        let ids: Vec<String> = events.lines().filter(|event| event.contains("\"t\":\"asked\"")).filter_map(|event| event.split('"').find(|part| part.starts_with("qa-"))).map(str::to_string).collect();
        line.iter().map(|word| ids.iter().enumerate().fold(word.clone(), |word, (at, id)| word.replace(&format!("{{{at}}}"), id))).collect()
    }

    fn say(&self, line: &[String], env: &Env) -> Answer {
        let line = self.filled(line);
        let answer = (self.answers)(&line[0], &line[1..], &self.repo(), env);
        Answer { stdout: self.plain(&answer.stdout), stderr: self.plain(&answer.stderr), code: answer.code }
    }

    fn files(&self) -> BTreeMap<String, String> {
        fn read(side: &Side, folder: &Path, found: &mut BTreeMap<String, String>) {
            let mut entries: Vec<_> = fs::read_dir(folder).expect("a folder").flatten().map(|entry| entry.path()).collect();
            entries.sort();
            for path in entries {
                // What a released agent had claimed is kept by the Rust side alone.
                if path.file_name().is_some_and(|name| name == ".git" || name == "holders.given-back") {
                    continue;
                }
                if path.is_dir() {
                    read(side, &path, found);
                } else {
                    let text = side.plain(&String::from_utf8_lossy(&fs::read(&path).expect("a file")));
                    found.entry(side.plain(&path.to_string_lossy())).or_default().push_str(&text);
                }
            }
        }
        let mut found = BTreeMap::new();
        read(self, Path::new(&self.dir.path("")), &mut found);
        found
    }

    fn claim(&self, agent: &str, rel: &str, minutes_ago: i64) {
        let tree = git_root(&self.repo(), &self.env);
        let holders = Holders { dir: holders_dir(&self.env) };
        let now_ms = now() - minutes_ago * MINUTE;
        holders.claim_file(&Claim { tree: &tree, session: "S2", agent, label: "a writer", rel, head: "abc", now_ms });
        holders.beat(&Beat { tree: &tree, session: if agent.is_empty() { "S2" } else { agent }, agent, now_ms, ..Beat::default() });
    }
}

fn sides() -> [Side; 2] {
    [Side::new(node), Side::new(rust)]
}

fn agree(sides: &[Side; 2], line: &[&str]) -> Answer {
    agree_with(sides, line, |side| side.env.clone())
}

fn agree_with(sides: &[Side; 2], line: &[&str], env: impl Fn(&Side) -> Env) -> Answer {
    let line = words(line);
    let [old, new] = [0, 1].map(|at| sides[at].say(&line, &env(&sides[at])));
    assert_eq!(new, old, "{line:?}");
    assert_eq!(sides[1].files(), sides[0].files(), "the files after {line:?}");
    new
}

#[test]
fn verdicts_and_their_report_are_the_same() {
    let sides = sides();
    for line in [
        &["gate-strictness"] as &[&str],
        &["gate-strictness", "list"],
        &["gate-strictness", "mark", "a-check"],
        &["gate-strictness", "mark", "", "fair"],
        &["gate-strictness", "mark", "a-check", "unfair"],
        &["gate-strictness", "report"],
        &["gate-strictness", "mark", "a-check", "stopped", "a plain", "rename  of ü"],
        &["gate-strictness", "mark", "a-check", "stopped"],
        &["gate-strictness", "mark", "a-check", "stopped", "third"],
        &["gate-strictness", "mark", "b-check", "fair", "right"],
        &["gate-strictness", "report", "more"],
    ] {
        agree(&sides, line);
    }
    let report = agree(&sides, &["gate-strictness", "report"]).stdout;
    assert!(report.starts_with("Loosen candidates") && report.contains("a-check: 3 / 0 / 0 / 0"), "{report}");
}

#[test]
fn questions_and_answers_are_the_same() {
    let sides = sides();
    let long = "w".repeat(1501);
    for line in [
        &["asked"] as &[&str],
        &["asked", "list"],
        &["asked", "add"],
        &["asked", "add", "--words", "Why is the door red?\nSay it.", "--project", "door"],
        &["asked", "add", "--words", "why is the DOOR red?  Say it."],
        &["asked", "add", "--words", "Who owns the bend?", "--at", "2026-01-02T03:04:05.000Z", "--answer", " He does. ", "--answered-at", "2026-01-03T03:04:05.000Z"],
        &["asked", "list"],
        &["asked", "list", "--all"],
        &["asked", "answer"],
        &["asked", "answer", "{0}"],
        &["asked", "answer", "qa-none", "It", "is"],
        &["asked", "answer", "qa-", "It", "is"],
        &["asked", "answer", "{0}", &long],
        &["asked", "answer", "{0}", "It", "is", "painted."],
        &["asked", "answer", "{0}", "And again."],
        &["asked", "dismiss"],
        &["asked", "dismiss", "{1}"],
        &["asked", "dismiss", "{1}", "no", "question"],
        &["asked", "project", "{1}"],
        &["asked", "project", "{1}", "the", "bend "],
        &["asked", "list", "--all"],
        &["asked", "seen"],
        &["asked", "notify"],
        &["asked", "notify", "off"],
        &["asked", "page"],
    ] {
        agree(&sides, line);
    }
}

#[test]
fn a_writers_own_release_is_the_same() {
    let sides = sides();
    for side in &sides {
        side.claim(DEAD, "src/a.rs", 1);
        side.claim(DEAD, "src/b.rs", 1);
        side.claim("", "src/a.rs", 1);
        side.claim(OTHER, "src/a.rs", 1);
    }
    let called = |agent: &str, files: &[&str]| {
        for side in &sides {
            record(&words(files), &side.repo(), &Caller { session: "S2", agent, call: "c" }, &side.env, now()).expect("recorded");
        }
    };
    agree(&sides, &["claims"]);
    agree(&sides, &["claims", "--help"]);
    agree(&sides, &["claims", "--done"]);
    agree(&sides, &["claims", "--done", "src/a.rs"]);
    called(DEAD, &["src/a.rs", "src/c.rs"]);
    agree(&sides, &["claims", "--done", "src/a.rs"]);
    let released = agree(&sides, &["claims", "--done", "src/c.rs", "src/a.rs"]);
    assert!(released.stdout.contains("released src/a.rs") && released.stdout.contains("no claim on src/c.rs"), "{released:?}");
    assert_eq!(agree(&sides, &["claims", "--done", "src/c.rs", "src/a.rs"]).code, 2, "the record was spent");
    called(DEAD, &["src/b.rs"]);
    assert!(agree(&sides, &["claims", "--done", "src/b.rs"]).stdout.contains("released src/b.rs"));
    called("", &["src/a.rs"]);
    assert!(agree(&sides, &["claims", "--done", "src/a.rs"]).stdout.contains("released src/a.rs"));
    called("", &["src/a.rs"]);
    called(OTHER, &["src/a.rs"]);
    assert_eq!(agree(&sides, &["claims", "--done", "src/a.rs"]).code, 2, "two writers named it");
}

#[test]
fn the_release_of_a_dead_agent_is_the_same() {
    let sides = sides();
    for side in &sides {
        side.claim(DEAD, "src/a.rs", 20);
        side.claim(BUSY, "src/b.rs", 1);
        side.dir.write("repo/.ai/agents.jsonl", "{\"ts\":\"2026-01-01T00:00:00.000Z\",\"id\":\"a1234567890\",\"status\":\"running\",\"model\":\"opus\"}\n{\"ts\":\"2026-01-01T00:00:00.000Z\",\"id\":\"a2234567890\",\"status\":\"running\"}\n");
        side.dir.write("home/projects/p/s/subagents/agent-a2234567890.jsonl", "{}\n");
    }
    let release = |id: &str, stamp_for: &str, age: i64| {
        agree_with(&sides, &["claims", "--release", id, "--reason", " its limit "], |side| {
            let mut env = side.env.clone();
            env.set(STAMP_ENV, &issue_stamp(stamp_for, &side.env, now() - age).expect("a stamp"));
            env
        })
    };
    for line in [
        &["claims", "--release"] as &[&str],
        &["claims", "--release", DEAD],
        &["claims", "--release", DEAD, "--reason"],
        &["claims", "--release", DEAD, "--reason", " "],
        &["claims", "--release", DEAD, "--reason", "why"],
        &["claims", "--release", DEAD, "--release", DEAD, "--reason", "why"],
    ] {
        assert_ne!(agree(&sides, line).code, 0, "{line:?}");
    }
    assert_eq!(release(DEAD, BUSY, 0).code, 2, "a stamp of another id");
    assert_eq!(release(DEAD, DEAD, 2 * MINUTE).code, 2, "an old stamp");
    assert_eq!(release(BUSY, BUSY, 0).code, 2, "an agent that wrote a minute ago");
    assert!(release("a37b9acc", "a37b9acc", 0).stderr.contains("names 2 agents"));
    assert!(release(DEAD, DEAD, 0).stdout.contains("released 2 claim(s)"));
    assert!(release(DEAD, DEAD, 0).stdout.contains("nothing to release"));
    assert!(release("a1234567890", "a1234567890", 0).stdout.contains("roster row is ended"));
    assert!(release("a2234567890", "a2234567890", 0).stderr.contains("wrote its transcript 0 min ago"));
}

#[test]
#[ignore = "reads the machine's own records"]
fn the_machines_own_records_read_alike() {
    let env = Env::from_process();
    for line in [&["gate-strictness", "report"] as &[&str], &["asked", "list"], &["asked", "list", "--all"], &["claims", "--help"]] {
        let args = words(&line[1..]);
        let (old, new) = (node(line[0], &args, KIT, &env), rust(line[0], &args, KIT, &env));
        println!("{line:?}: {} lines, code {}", old.stdout.lines().count(), old.code);
        assert!(old == new, "{line:?}: {:?}", old.stdout.lines().zip(new.stdout.lines()).find(|(a, b)| a != b));
    }
}
