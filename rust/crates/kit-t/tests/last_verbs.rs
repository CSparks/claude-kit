//! The verbs ported last, each line through `scripts/t.mjs` and through this library on a store of its own: the same output,
//! error text, exit code and files. Every line's own writes are on record too.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use kit_base::clock::Clock;
use kit_base::paths::git_root;
use kit_base::Env;
use kit_store::command::{Answer, Call};
use kit_store::store_writes::{stamp_of, verbs_left, Stamp};
use kit_store::turn_state::TurnStore;
use regex::Regex;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const CONFIG: &str = "# a comment\npriorities: [critical, high, medium, low]\nstatuses:\n  flow: [todo, doing, review, done] # the board\nids:\n  key: \"TST\"\n  pad: 3\nbroker:\n  suite:\n    - one\n    - two\n  poll_ms: 5 # slow\nflow_map: { a: 1 }\n\n# the end\n";
const HISTORY_ENDS: &str = "## History\n- [2026-01-02 03:04] (status) todo\n";
/// The time stamps of a run, which differ by a minute at most.
static OWN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d{4}-\d\d-\d\d( \d\d:\d\d)?").expect("a pattern"));

/// A project, another one to move to, and the machine's own folders.
struct Side {
    dir: PathBuf,
    is_old: bool,
}

impl Drop for Side {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn walk(folder: &Path, found: &mut Vec<PathBuf>) {
    for path in fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            walk(&path, found);
        } else {
            found.push(path);
        }
    }
}

fn git(cwd: &Path, words: &[&str]) {
    let done = Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "core.autocrlf=false"]).args(words).current_dir(cwd).output().expect("git starts");
    assert!(done.status.success(), "{words:?}: {done:?}");
}

impl Side {
    fn new(name: &str, is_old: bool) -> Side {
        let side = Side { dir: std::env::temp_dir().join(format!("kit-t-last-{name}-{}-{}", if is_old { "old" } else { "new" }, std::process::id())), is_old };
        side.file("here/.ai/config.yml", CONFIG);
        side.file("there/.ai/config.yml", "ids:\n  key: OTH\n  pad: 3\n");
        side.file("there/deep/file.txt", "x");
        side.file("bare/file.txt", "x");
        let projects = serde_json::json!({ "here": side.at("here"), "there": side.at("there") });
        side.file("machine/registry.json", &serde_json::json!({ "user": "ann", "projects": projects }).to_string());
        fs::create_dir_all(side.dir.join("machine/temp")).unwrap();
        for (id, more) in [("TST-T001", "priority: medium\n"), ("TST-T002", "priority: critical\nasked: 3\naka: [OLD-T009]\n")] {
            side.file(&format!("here/.ai/tickets/{id}-a-gate.md"), &format!("---\nid: {id}\ntitle: The gate\ntype: feature\nstatus: todo\n{more}links: []\n---\n\n## Description\nIt rusts.\n\n{HISTORY_ENDS}"));
        }
        side.file("here/.ai/decisions/TST-D001-green.md", "---\nid: TST-D001\ntitle: Green\nstatus: decided\n---\n\nGreen.\n");
        for (id, body) in [("TST-Q001", "**Q:** Which one?\n\n**Resolution:** <answer>\n"), ("TST-Q002", "**Q:** Why?\n\n<!-- a note -->\n"), ("TST-Q003", "**Q:** When?")] {
            side.file(&format!("here/.ai/questions/{id}-q.md"), &format!("---\nid: {id}\ntitle: A question\nstatus: open\n---\n\n{body}"));
        }
        side.file("here/.ai/inbox/2026-01-01-0900.md", "(feature) the gate squeaks\n\n");
        side.file("here/.ai/notes/plain.md", "no block\n");
        side
    }

    fn at(&self, below: &str) -> String {
        self.dir.join(below).to_string_lossy().into_owned()
    }

    fn file(&self, below: &str, text: &str) {
        let path = self.dir.join(below);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn env(&self) -> Env {
        let mut env = Env::from_process();
        for name in ["CLAUDE_PROJECT_DIR", "CLAUDE_KIT_UNBOUNDED_AI", "KIT_USER", "CLAUDE_SESSION_ID", "CLAUDE_CODE_SESSION_ID"] {
            env.remove(name);
        }
        for (name, below) in [
            ("CLAUDE_KIT_REGISTRY", "registry.json"),
            ("CLAUDE_KIT_TURN_STATE", "turns"),
            ("CLAUDE_KIT_DB", "cache/items.db"),
            ("CLAUDE_KIT_CACHE_DIR", "cache"),
            ("CLAUDE_KIT_HOOK_SERVICE_DIR", "service"),
            ("TEMP", "temp"),
            ("TMP", "temp"),
            ("TMPDIR", "temp"),
        ] {
            env.set(name, &self.at(&format!("machine/{below}")));
        }
        env
    }

    /// The text without the folder and the times of this side.
    fn plain(&self, text: &str) -> String {
        let root = self.at("");
        let root = root.trim_end_matches(['/', '\\']);
        let text = text.replace(&root.replace('\\', "\\\\"), "<dir>").replace(root, "<dir>").replace(&root.replace('\\', "/"), "<dir>");
        OWN.replace_all(&text, "<time>").into_owned()
    }

    fn run(&self, cwd: &str, line: &[&str]) -> Answer {
        let env = self.env();
        let answer = if self.is_old {
            let done = Command::new("node").arg(format!("{KIT}/scripts/t.mjs")).args(line).current_dir(self.at(cwd)).env_clear().envs(env.iter()).output().expect("node starts");
            let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
            Answer { stdout: text(&done.stdout), stderr: text(&done.stderr), code: done.status.code().unwrap_or(-1) }
        } else {
            let words = line.iter().map(|word| (*word).to_string()).collect();
            kit_t::run(&Call::new(words, self.at(cwd), env, KIT.to_string(), Clock::system().now_ms)).expect("it answers every verb")
        };
        Answer { stdout: self.plain(&answer.stdout), stderr: self.plain(&answer.stderr), code: answer.code }
    }

    fn paths(&self) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for store in ["here/.ai", "there/.ai"] {
            walk(&self.dir.join(store), &mut found);
        }
        found.sort();
        found
    }

    fn files(&self) -> BTreeMap<String, String> {
        let text = |path: &PathBuf| self.plain(&String::from_utf8_lossy(&fs::read(path).expect("a file")));
        self.paths().iter().map(|path| (self.plain(&path.to_string_lossy()), text(path))).collect()
    }

    fn stamps(&self) -> BTreeMap<String, Stamp> {
        self.paths().iter().map(|path| path.to_string_lossy().into_owned()).map(|path| (path.clone(), stamp_of(&path))).collect()
    }
}

struct Pair([Side; 2]);

impl Pair {
    fn new(name: &str) -> Pair {
        Pair([true, false].map(|is_old| Side::new(name, is_old)))
    }

    fn each(&self, act: impl Fn(&Side)) {
        self.0.iter().for_each(act);
    }

    fn agree_in(&self, cwd: &str, line: &[&str]) -> Answer {
        let [old, new] = &self.0;
        let wanted = old.run(cwd, line);
        let (before, since) = (new.stamps(), Clock::system().now_ms);
        let said = new.run(cwd, line);
        assert_eq!(said, wanted, "{line:?}");
        assert_eq!(new.files(), old.files(), "the files after {line:?}");
        let (after, turns) = (new.stamps(), TurnStore::of(&new.env()));
        for path in before.keys().chain(after.keys()) {
            let (was, is) = (before.get(path).copied().flatten(), after.get(path).copied().flatten());
            assert!(was == is || verbs_left(&turns, path, was, is, since), "{line:?} left {path} without a record");
        }
        said
    }

    fn agree(&self, line: &[&str]) -> Answer {
        self.agree_in("here", line)
    }
}

#[test]
fn a_ticket_asked_again_and_a_question_are_the_same() {
    let pair = Pair::new("asked");
    for line in [
        &["asked"] as &[&str],
        &["asked", "TST-T009"],
        &["asked", "TST-T001"],
        &["asked", "TST-T001", "--note", "he said it twice"],
        &["asked", "TST-T002"],
        &["ask"],
        &["ask", "TST-Q001"],
        &["ask", "TST-T001", "--session", "s1"],
        &["ask", "TST-Q001", "--session", "s1"],
        &["resolve", "TST-Q001"],
        &["resolve", "TST-Q001", "The", "left $1 one"],
        &["resolve", "TST-Q001", "again"],
        &["resolve", "TST-Q002", "Because", "--by", "bob"],
        &["resolve", "TST-Q003", "Soon"],
        &["resolve", "TST-Q009", "x"],
    ] {
        pair.agree(line);
    }
    pair.each(|side| side.file("here/.ai/.session", "{\"session\":\"kept\"}"));
    assert_eq!(pair.agree(&["ask", "TST-Q002"]).stdout, "ask: TST-Q002 asked by kept\n");
}

#[test]
fn a_moved_item_is_the_same_in_both_stores() {
    let pair = Pair::new("move");
    for line in [
        &["move"] as &[&str],
        &["move", "TST-T001"],
        &["move", "TST-T009", "../there"],
        &["move", "TST-T001", "../bare"],
        &["move", "TST-T001", "."],
        &["move", "tst-t001", "../there/deep"],
        &["move", "TST-T002", "../there"],
        &["move", "TST-D001", "../there"],
        &["move", "TST-NOTES-plain", "../there"],
        &["move", "TST-INBOX-2026-01-01-0900", "../there"],
    ] {
        pair.agree(line);
    }
    let there = pair.0[1].files();
    assert!(there.keys().any(|path| path.contains("OTH-T002-a-gate.md")) && there.keys().any(|path| path.contains("there") && path.contains("inbox")), "{:?}", there.keys());
}

#[test]
fn a_move_that_would_replace_a_file_writes_nothing() {
    let pair = Pair::new("held");
    pair.each(|side| side.file("there/.ai/inbox/2026-01-01-0900.md", "another\n"));
    let answer = pair.agree(&["move", "TST-INBOX-2026-01-01-0900", "../there"]);
    assert!(answer.code == 1 && answer.stderr.contains("already exists"), "{answer:?}");
}

#[test]
fn the_tests_red_on_purpose_are_the_same() {
    let pair = Pair::new("red");
    for line in [
        &["red-by-design"] as &[&str],
        &["red-by-design", "list"],
        &["red-by-design", "add"],
        &["red-by-design", "add", "a::b"],
        &["red-by-design", "add", "a::b", "--decided-by", "nothing"],
        &["red-by-design", "add", "a::b", "--decided-by", "TST-D009", "--reason", "x"],
        &["red-by-design", "add", "a::b", "--decided-by", "TST-D001"],
        &["red-by-design", "add", "::a::b", "is \"red\"", "--decided-by", "TST-D001, TST-T001", "--reason", "it \"must\"  be", "--owner", "ann"],
        &["red-by-design", "add", "::a::b", "is \"red\"", "--decided-by", "TST-D001", "--reason", "still"],
        &["red-by-design", "list"],
        &["red-by-design", "remove", "none"],
        &["red-by-design", "remove", "a::b is 'red'"],
        &["red-by-design", "list"],
    ] {
        pair.agree(line);
    }
    pair.each(|side| side.file("here/.ai/red-by-design/old.md", "---\ntest: old\ndecided_by: [TST-D001]\nreason: r\ndate: 2026-01-01\n---\n"));
    assert!(pair.agree(&["red-by-design", "list"]).stdout.contains("d, stale) TST-D001; fix: unsigned; r"));
}

#[test]
fn a_setting_is_read_and_set_the_same() {
    let pair = Pair::new("config");
    for line in [
        &["config"] as &[&str],
        &["config", "get"],
        &["config", "get", "."],
        &["config", "put", "ids.key", "x"],
        &["config", "get", "ids.key"],
        &["config", "get", "ids"],
        &["config", "get", "statuses.flow"],
        &["config", "get", "statuses.flow.1"],
        &["config", "get", "nothing.here"],
        &["config", "set", "ids.key"],
        &["config", "set", "ids.pad", "4"],
        &["config", "set", "ids.pad", "4"],
        &["config", "set", "ids", "x"],
        &["config", "set", "flow_map.b", "2"],
        &["config", "set", "statuses.flow.x", "2"],
        &["config", "set", "new.deep.key", "true"],
        &["config", "set", "new.deep.other", "a", "b: c", "-7", "null"],
        &["config", "set", "new.path", "C:\\a b"],
        &["config", "set", "new.quote", "it's \"so\""],
        &["config", "set", "new.quote", "it's"],
        &["config", "set", "new.quote", "a \"b\""],
        &["config", "set", "broker.poll_ms", "7.5"],
        &["config", "set", "broker.poll_ms", "x"],
        &["config", "set", "broker.poll_ms", "1", "2"],
        &["config", "set", "broker.suite", "cargo t -p a", "b"],
        &["config", "set", "broker.nope", "1"],
        &["config", "set", "broker.affected.conformance", "cargo t -p game --test conformance"],
        &["config", "set", "broker.affected.match", "letter"],
        &["config", "set", "broker.parallelism.jobs", "auto"],
        &["config", "set", "broker.batch", "0"],
        &["config", "set", "broker.precheck", "yes"],
        &["config", "set", "broker.nightly_at", "25:00"],
        &["config", "get", "broker"],
    ] {
        pair.agree(line);
    }
    let bare = pair.0[1].at("bare");
    let answer = pair.0[1].run("here", &["config", "get", "ids.key", "--root", &bare]);
    assert!(answer.code == 1 && answer.stderr.contains("t config: no ") && answer.stderr.ends_with("config.yml to edit\n"), "{answer:?}");
}

#[test]
fn a_receipt_lists_the_same_commits() {
    let pair = Pair::new("receipt");
    // Both sides commit at one time, so the commits have the same ids.
    let now = Clock::system().now_ms / 1000;
    pair.each(|side| {
        let here = side.dir.join("here");
        git(&here, &["init", "-q", "-b", "main"]);
        git(&here, &["config", "user.email", "t@t"]);
        for (at, subject) in ["the start", "TST-T001: a gate", "a lamp"].iter().enumerate() {
            side.file(&format!("here/src/{at}.rs"), subject);
            git(&here, &["add", &format!("src/{at}.rs")]);
            let time = format!("@{} +0000", now - 60 + at as i64);
            let done = Command::new("git").args(["-c", "user.name=t", "commit", "-q", "-m", subject]).env("GIT_AUTHOR_DATE", &time).env("GIT_COMMITTER_DATE", &time).current_dir(&here).status().expect("git starts");
            assert!(done.success());
        }
    });
    let all = pair.agree(&["receipt"]).stdout;
    assert!(all.starts_with("Landing receipt, in the last 60 minutes") && all.contains("a gate | TST-T001 | ") && all.contains("a lamp"), "{all}");
    let one = pair.agree(&["receipt", "--since", "HEAD~1"]).stdout;
    assert!(one.contains("a lamp") && !one.contains("a gate"), "{one}");
    pair.agree(&["receipt", "--since", "2h"]);
    pair.agree(&["receipt", "--since", "1s"]);
    pair.agree(&["receipt", "--since", "yesterday"]);
    pair.agree_in("bare", &["receipt"]);

    // The landing alert listed commits in this turn, or longer ago than the window.
    let list = |at_s: i64| {
        pair.each(|side| {
            let state = serde_json::json!({ "listed": ["x", "y"], "turnStartMs": (now - 59) * 1000, "at": at_s * 1000 });
            TurnStore::of(&side.env()).write(&git_root(&side.at("here"), &side.env()), &state, "land");
        });
    };
    list(now);
    let turn = pair.agree(&["receipt"]).stdout;
    assert!(turn.contains("landing-alert's last listing") && turn.contains("2 commit(s) listed") && turn.contains("a gate"), "{turn}");
    list(now - 2 * 60 * 60);
    assert!(pair.agree(&["receipt"]).stdout.contains("in the last 60 minutes"));
}
