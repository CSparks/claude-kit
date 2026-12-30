//! Every file a verb writes is on record as its own write, so the check of shell calls names none as one by hand; and what a
//! verb says when a part of its work fails.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use kit_base::clock::Clock;
use kit_base::Env;
use kit_store::command::{Answer, Call};
use kit_store::store_writes::{stamp_of, verbs_left, Stamp};
use kit_store::tickets::frontmatter::{field, frontmatter_block};
use kit_store::turn_state::TurnStore;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const CONFIG: &str = "classifications:\n  feature: { routes_to: backlog }\n  bug: { routes_to: backlog }\nstatuses:\n  flow: [todo, doing, review, done]\n  human_only: [done]\nids:\n  key: \"TST\"\n  pad: 3\n";
const FRAMEWORK: &str = "ids:\n  key: RG\n  pad: 3\nclassifications:\n  chore: { routes_to: tickets }\n";
const DECIDED: &str = "**Decision:** Paint the gate green. [restates-ok: a test]\n\n**Why:** it rusts.\n";
const DECIDE: [&str; 3] = ["decide", "--file", "draft.md"];

/// A project of its own, with its own machine folders.
struct Store(PathBuf);

impl Drop for Store {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn walk(folder: &Path, found: &mut BTreeMap<String, Stamp>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten().filter(|entry| !entry.file_name().to_string_lossy().starts_with('.')) {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, found);
        } else {
            let path = path.to_string_lossy().into_owned();
            let stamp = stamp_of(&path);
            found.insert(path, stamp);
        }
    }
}

impl Store {
    fn new(name: &str) -> Store {
        let store = Store(std::env::temp_dir().join(format!("kit-t-records-{name}-{}", std::process::id())));
        store.file(".ai/config.yml", CONFIG);
        let projects = serde_json::json!({ "project": store.at(""), "rapid-game": store.at("rapid-game") });
        store.file("machine/registry.json", &serde_json::json!({ "user": "ann", "projects": projects }).to_string());
        fs::create_dir_all(store.at("machine/temp")).unwrap();
        for (id, title) in [("TST-T001", "The gate rusts"), ("TST-T002", "The lamp is dark")] {
            store.file(
                &format!(".ai/tickets/{id}-seed.md"),
                &format!("---\nid: {id}\ntitle: {title}\ntype: feature\nstatus: todo\npriority: high\nlinks: []\nfiles: []\nsupersedes:\nsuperseded_by:\n---\n\n## Description\nx\n\n## Plan\n1.\n\n## Acceptance Criteria\n- [ ] first\n\n## Notes\n\n## History\n"),
            );
        }
        store
    }

    fn at(&self, below: &str) -> PathBuf {
        if below.is_empty() { self.0.clone() } else { self.0.join(below) }
    }

    fn file(&self, below: &str, text: impl AsRef<[u8]>) {
        let path = self.at(below);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn draft(&self, front: &str) {
        self.file("draft.md", format!("---\n{front}\n---\n\n{DECIDED}"));
    }

    fn env(&self) -> Env {
        let mut env = Env::from_process();
        for name in ["CLAUDE_PROJECT_DIR", "CLAUDE_KIT_UNBOUNDED_AI", "KIT_USER"] {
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
            env.set(name, &self.at("machine").join(below).to_string_lossy());
        }
        env
    }

    fn run_in(&self, env: Env, line: &[&str]) -> Answer {
        let args = line.iter().map(|word| word.to_string()).collect();
        kit_t::run(&Call::new(args, self.at("").to_string_lossy().into_owned(), env, KIT.to_string(), Clock::system().now_ms)).expect("this program answers it")
    }

    fn run(&self, line: &[&str]) -> Answer {
        self.run_in(self.env(), line)
    }

    fn files(&self) -> BTreeMap<String, Stamp> {
        let mut found = BTreeMap::new();
        walk(&self.at(".ai"), &mut found);
        walk(&self.at("rapid-game/.ai"), &mut found);
        found
    }

    /// Runs a verb that succeeds, and gives how many files it changed, each of them on record.
    fn is_on_record(&self, line: &[&str]) -> usize {
        let (before, since, env) = (self.files(), Clock::system().now_ms, self.env());
        let answer = self.run(line);
        assert!(answer.code == 0 && !answer.stderr.contains("board index failed"), "{line:?}: {answer:?}");
        let after = self.files();
        let turns = TurnStore::of(&env);
        let changed: Vec<&String> = before.keys().chain(after.keys().filter(|path| !before.contains_key(*path))).filter(|path| before.get(*path) != after.get(*path)).collect();
        for path in &changed {
            let (was, is) = (before.get(*path).copied().flatten(), after.get(*path).copied().flatten());
            assert!(verbs_left(&turns, path, was, is, since), "{line:?} left {path} without a record");
        }
        assert!(!changed.is_empty(), "{line:?} changed nothing");
        changed.len()
    }

    /// The text of the only file in `folder` whose name starts with `start`.
    fn text(&self, folder: &str, start: &str) -> String {
        let mut found = fs::read_dir(self.at(folder)).unwrap().flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with(start));
        let text = fs::read_to_string(found.next().unwrap_or_else(|| panic!("no {start} in {folder}")).path()).unwrap();
        assert!(found.next().is_none(), "{start} is there twice");
        text
    }
}

#[test]
fn a_changed_item_is_on_record() {
    let store = Store::new("items");
    store.file("text.md", "a plan\n");
    for line in [
        &["new", "feature", "A new wish", "--description", "why"] as &[&str],
        &["note", "A finding", "--body", "text"],
        &["epic", "A large work"],
        &["request", "A request"],
        &["question", "Which one?"],
        &["notes", "TST-T001", "some prose"],
        &["edit", "TST-T001", "--section", "Plan", "--file", "text.md"],
        &["comment", "TST-T001", "@bob look", "--author", "ann"],
        &["ack", "TST-T001#1", "--agent", "bob"],
        &["criterion", "TST-T001", "second"],
        &["tick", "TST-T001", "1"],
        &["untick", "TST-T001", "1"],
        &["files", "TST-T001", "a.rs", "b.rs"],
        &["files", "TST-T001", "a.rs", "--remove"],
        &["link", "TST-T001", "link", "TST-T002"],
        &["unlink", "TST-T001", "link", "TST-T002"],
        &["link", "TST-T001", "supersedes", "TST-T002"],
        &["unlink", "TST-T001", "supersedes", "TST-T002"],
        &["status", "TST-T001", "doing"],
        &["status", "TST-T001", "done", "--human"],
        &["status", "TST-T001", "todo", "--remaining", "the latch"],
        &["status", "TST-T002", "review"],
        &["session", "one"],
        &["session", "two", "--append"],
        &["session", "--fix", "two", "three"],
        &["session", "--drop", "one"],
        &["session", "--replace", "--file", "text.md"],
        &["uat", "--run", "the game", "--do", "jump"],
        &["uat", "--elsewhere", "I played it on the couch"],
    ] {
        store.is_on_record(line);
    }
    // The board was written too, so it was among the files looked at.
    assert!(store.at(".ai/tickets/INDEX.md").exists());
}

#[test]
fn a_decision_and_all_it_moves_are_on_record() {
    let store = Store::new("decision");
    store.file("rapid-game/rust/x", "");
    store.file("rapid-game/.ai/config.yml", FRAMEWORK);
    for name in ["2026-01-01-0900", "2026-01-02-0900", "2026-01-03-0900"] {
        store.file(&format!(".ai/inbox/{name}.md"), "(feature) the gate squeaks\n");
    }
    store.draft("title: The shared crate owns the gate\nsummary: moves into rg-gate\nsigns: TST-T001");
    let changed = store.is_on_record(&["decide", "--file", "draft.md", "--from", "2026-01-01-0900"]);
    assert!(store.text("rapid-game/.ai/tickets", "RG-T001").contains("The shared crate owns the gate"));
    // The decision, its ticket, both ends of the note, the anchor and the framework's ticket.
    assert!(changed >= 6, "{changed}");
    store.draft("title: A lamp for the yard\nsummary: brighter");
    store.is_on_record(&DECIDE);
    store.is_on_record(&["sign", "TST-D002", "TST-T002"]);
    store.is_on_record(&["revise", "TST-D002", "--summary", "much brighter", "--supersedes", "TST-D001"]);
    store.is_on_record(&["triage", "2026-01-02-0900"]);
    store.is_on_record(&["triage", "2026-01-03-0900", "--skip"]);
}

#[test]
fn a_recorded_decision_goes_on_when_what_follows_it_fails() {
    let store = Store::new("goes-on");
    store.file(".ai/tickets/TST-T003-bare.md", "no block\n");
    store.file(".ai/inbox/2026-01-01-0900.md", "he said green\n");
    store.file(".ai/inbox/triaged", "a file in the place of the folder");
    store.draft("title: A green gate\nsummary: green\nsigns: TST-T003");
    let answer = store.run(&["decide", "--file", "draft.md", "--from", "2026-01-01-0900"]);
    assert!(answer.code == 0 && answer.stdout.contains("decide: TST-D001 -> "), "{answer:?}");
    assert!(answer.stderr.contains("TST-D001 is recorded, but not every ticket it signs is marked (TST-T003: "), "{}", answer.stderr);
    assert!(answer.stderr.contains("TST-D001 is recorded, but the note 2026-01-01-0900.md is still in the inbox ("), "{}", answer.stderr);
    assert!(fs::read_to_string(store.at(".ai/SESSION.md")).unwrap().contains("TST-D001"));
    assert!(store.at(".ai/inbox/2026-01-01-0900.md").exists() && store.text(".ai/decisions", "TST-D001").contains("Paint the gate green."));
}

#[test]
fn a_capture_that_stays_after_its_ticket_is_written_names_the_ticket() {
    let store = Store::new("stays");
    store.file(".ai/inbox/2026-01-01-0900.md", "(feature) the gate squeaks\n");
    store.file(".ai/inbox/triaged", "a file in the place of the folder");
    let answer = store.run(&["triage", "2026-01-01-0900"]);
    assert!(answer.code != 0 && answer.stderr.contains("the ticket TST-T003 is written (") && answer.stderr.contains("2026-01-01-0900.md --skip"), "{answer:?}");
    assert!(store.text(".ai/tickets", "TST-T003").contains("the gate squeaks"));
}

#[test]
fn a_draft_that_is_not_utf_8_is_refused() {
    let store = Store::new("bytes");
    store.file("draft.md", [b"---\ntitle: Caf\xe9\n---\n\n".as_slice(), DECIDED.as_bytes()].concat());
    let answer = store.run(&DECIDE);
    assert!(answer.code != 0 && answer.stderr.contains("is not UTF-8"), "{answer:?}");
    assert!(!store.at(".ai/decisions").exists() || fs::read_dir(store.at(".ai/decisions")).unwrap().next().is_none());
}

#[test]
fn a_title_with_a_number_sign_is_kept_or_its_cut_is_told() {
    let store = Store::new("title");
    let title = |folder: &str, start: &str| field(frontmatter_block(&store.text(folder, start)), "title");
    store.draft("title: Fix road #3 first\nsummary: roads");
    let answer = store.run(&DECIDE);
    assert!(answer.code == 0 && answer.stderr.contains("the title ends before \"#3 first\""), "{answer:?}");
    assert_eq!(title(".ai/decisions", "TST-D001"), "Fix road");
    store.draft("title: \"Paint fence #4 blue\"\nsummary: a fence");
    let answer = store.run(&DECIDE);
    assert!(answer.code == 0 && !answer.stderr.contains("ends before"), "{answer:?}");
    assert_eq!(title(".ai/decisions", "TST-D002"), "Paint fence #4 blue");
    assert_eq!(store.run(&["new", "feature", "Mend road #5 first"]).code, 0);
    assert_eq!(title(".ai/tickets", "TST-T003"), "Mend road #5 first");
}

#[test]
fn a_database_that_does_not_answer_is_named_for_both_checks() {
    let store = Store::new("database");
    store.file("draft.md", format!("---\ntitle: A green gate\nsummary: green\n---\n\n{}", DECIDED.replace(" [restates-ok: a test]", "")));
    let mut env = store.env();
    env.set("CLAUDE_KIT_DB", &store.at("machine/temp").to_string_lossy());
    let answer = store.run_in(env, &DECIDE);
    assert!(answer.code == 0 && answer.stdout.contains("decide: TST-D001 -> "), "{answer:?}");
    for check in ["has a title like this one: ", "says the same: "] {
        assert!(answer.stderr.contains(&format!("t decide: not checked whether an earlier decision {check}")), "{}", answer.stderr);
    }
}
