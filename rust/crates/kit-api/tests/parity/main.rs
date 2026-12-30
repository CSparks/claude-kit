//! The same command lines through the JavaScript and through this program, each on its own copy of a store: the same output,
//! error text, exit code and files.
//!
//! `transcript_lines` takes a real store and lines said in real sessions: `KIT_PARITY_STORE` is a project folder with an
//! `.ai`, `KIT_PARITY_LINES` a file with one JSON list of words a line, the command first (see `examples/said_lines.rs`).

mod decisions;
mod side;

use std::path::{Path, PathBuf};

use side::{differing, Side};

fn home(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("kit-parity-{name}-{}", std::process::id()))
}

/// What differs, line by line, then in the files at the end.
fn differences(store: &Path, lines: &[Vec<String>], at_each: bool, name: &str) -> Vec<String> {
    let home = home(name);
    let (old, new) = (Side::new(&home.join("old"), store), Side::new(&home.join("new"), store));
    let (before, mut found) = (old.files(), Vec::new());
    for line in lines {
        let (node, rust) = (old.node(line), new.rust(line));
        println!("{line:?} {:?} {:?} {:?}", node.code, node.stdout.lines().last(), node.stderr.lines().next());
        if node != rust {
            found.push(format!("{line:?}\n  node {node:?}\n  rust {rust:?}"));
        }
        if at_each {
            found.extend(differing(&old.files(), &new.files()).into_iter().map(|file| format!("{line:?}\n  {file}")));
        }
    }
    found.extend(differing(&old.files(), &new.files()));
    assert!(!differing(&before, &old.files()).is_empty(), "the JavaScript wrote nothing: nothing was compared");
    let _ = std::fs::remove_dir_all(&home);
    found
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
    std::fs::write(path, text).expect("file");
}

/// A project with one item of each shape the verbs change.
fn small_store(home: &Path) {
    let ai = home.join(".ai");
    let file = |rel: &str, text: &str| write(&ai.join(rel), text);
    file(
        "config.yml",
        "ids:\n  key: ZZ\n  pad: 3\npriorities: [critical, high, medium, low]\nstatuses:\n  flow: [todo, doing, review, done]\n  human_only: [done]\nuat:\n  default: required\nclassifications:\n  bug: { routes_to: tickets, priority: high }\n  feature: { routes_to: backlog }\n  regression: { routes_to: tickets }\n  decision: { routes_to: decisions }\nroadmap_mode: generated\n",
    );
    let item = |head: &str, body: &str| format!("---\n{head}\n---\n\n{body}");
    let body = "## Description\nText.\n\n## Acceptance Criteria\n<!-- hint -->\n- [ ] the door opens\n- [x] the door shuts\n\n## Plan\n1.\n\n## History\n- [2026-01-01 10:00] (created) bug\n";
    file("tickets/ZZ-T001-door.md", &item("id: ZZ-T001\ntitle: The door sticks\ntype: bug\nstatus: todo\npriority: high\nlabels: []\nlinks: []\nfiles: []\nsupersedes:\nsuperseded_by:\nupdated: 2026-01-01T10:00:00Z", body));
    file("tickets/ZZ-T002-window.md", &item("id: ZZ-T002\ntitle: The window rattles in strong wind\ntype: bug\nstatus: review\npriority: low\nlabels: [uat-lapsed, wind]\nlinks: [ZZ-T001]", body));
    file("tickets/ZZ-T003-roof.md", &item("id: ZZ-T003\ntitle: Roof\ntype: feature\nstatus: doing\npriority: low", body).replace('\n', "\r\n"));
    file("tickets/archive/ZZ-T004-gate.md", &item("id: ZZ-T004\ntitle: Gate\ntype: bug\nstatus: done\npriority: low", "## History\n- [2026-01-01 10:00] (landed) abc1234 fix\n"));
    file("decisions/ZZ-D001-paint.md", &item("id: ZZ-D001\ntitle: Paint\nstatus: decided", "**Decided:** red\n"));
    file("notes/_TEMPLATE.md", &item("id: KEY-N000\ntitle: <title>\nlinks: []\ncreated: <YYYY-MM-DD>", "<the observation — one paragraph>\n"));
    file("epics/_TEMPLATE.md", &item("id: KEY-E000\ntitle: <title>   # a line\ntype: epic\npriority: medium       # critical | high\nlinks: []\ncreated: <now>\nupdated: <now>", "## Description\n<what and why>\n\n## History\n<!-- one line -->\n- [<YYYY-MM-DD HH:MM>] (created)\n"));
    file("questions/_TEMPLATE.md", &item("id: KEY-Q000\nstatus: open\nanswerable_by: chris   # chris | claude\ncreated: <now>", "**Q:** <the question>\n"));
    file("SESSION.md", "# SESSION\n\n## State\n\n- [2026-01-01 10:00] one\n  more\n- [2026-01-01 09:00] two\n");
    write(&home.join("draft.md"), "  \nA draft.\n\nSecond paragraph.\n\n");
    write(&home.join("ticket.md"), "Lead words\n\n## Acceptance Criteria\n- [ ] first\n- [ ] second\n\n## Notes\nkept\n");
}

fn lines(said: &[&[&str]]) -> Vec<Vec<String>> {
    said.iter().map(|line| line.iter().map(|word| (*word).to_string()).collect()).collect()
}

fn agrees(name: &str, said: &[&[&str]]) {
    let store = home(&format!("{name}-store"));
    small_store(&store);
    let found = differences(&store, &lines(said), true, name);
    let _ = std::fs::remove_dir_all(&store);
    assert!(found.is_empty(), "{} differ:\n{}", found.len(), found.join("\n"));
}

#[test]
fn notes_edits_and_comments_are_the_same() {
    agrees(
        "prose",
        &[
            &["t", "notes", "ZZ-T001", "one", "two"],
            &["t", "notes", "ZZ-T001", "again $& `x`"],
            &["t", "notes", "ZZ-T003", "--file", "draft.md"],
            &["t", "notes", "ZZ-D001", "a decision takes notes"],
            &["t", "notes", "ZZ-T999", "x"],
            &["t", "notes", "ZZ-T001", "  "],
            &["t", "notes"],
            &["t", "notes", "ZZ-T001", "--file", "missing.md"],
            &["t", "edit", "ZZ-T001", "--section", "plan", "--file", "draft.md"],
            &["t", "edit", "ZZ-T003", "--section", "Body", "--file", "draft.md"],
            &["t", "edit", "ZZ-T002", "--section", "Notes", "--file", "draft.md"],
            &["t", "edit", "ZZ-T001", "--section", "Other", "--file", "draft.md"],
            &["t", "edit", "ZZ-T001"],
            &["t", "comment", "ZZ-T001", "short @claude @ann @claude"],
            &["t", "comment", "ZZ-T001", "--file", "draft.md", "--author", "ann"],
            &["t", "comment", "ZZ-T001", "x", "--priority", "high"],
            &["t", "comment", "ZZ-T001"],
            &["t", "ack", "ZZ-T001#2", "--agent", "claude"],
            &["t", "ack", "ZZ-T001#2", "--agent", "claude"],
            &["t", "ack", "ZZ-T001#9", "--agent", "claude"],
            &["t", "ack", "ZZ-T001"],
            &["t", "ack", "ZZ-T001#1"],
        ],
    );
}

#[test]
fn states_criteria_links_and_files_are_the_same() {
    agrees(
        "states",
        &[
            &["t", "status", "ZZ-T001", "doing"],
            &["t", "status", "ZZ-T002", "doing", "--note", "started"],
            &["t", "status", "ZZ-T001", "doing", "--no-trail-check", "small"],
            &["t", "status", "ZZ-T001", "review", "--fixed-commit", "abc1234"],
            &["t", "status", "ZZ-T001", "done"],
            &["t", "status", "ZZ-T001", "done", "--lapsed"],
            &["t", "status", "ZZ-T001", "done", "--human"],
            &["t", "status", "ZZ-T002", "done", "--human"],
            &["t", "status", "ZZ-T002", "todo"],
            &["t", "status", "ZZ-T004", "todo"],
            &["t", "status", "ZZ-T004", "todo", "--remaining", "the latch"],
            &["t", "status", "ZZ-T001", "gone"],
            &["t", "status", "ZZ-T999", "todo"],
            &["t", "status", "ZZ-T001"],
            &["t", "tick", "ZZ-T002", "opens"],
            &["t", "tick", "ZZ-T002", "1"],
            &["t", "tick", "ZZ-T003", "1", "--note", "seen"],
            &["t", "untick", "ZZ-T002", "2"],
            &["t", "tick", "ZZ-T002", "zzz"],
            &["t", "tick", "ZZ-T002", "door"],
            &["t", "tick", "ZZ-T002"],
            &["t", "criterion", "ZZ-T003", "the roof holds"],
            &["t", "criterion", "ZZ-T003"],
            &["t", "link", "ZZ-T002", "supersedes", "ZZ-T003"],
            &["t", "unlink", "ZZ-T003", "superseded_by", "ZZ-T002"],
            &["t", "link", "ZZ-T002", "link", "ZZ-D001"],
            &["t", "unlink", "ZZ-T002", "link", "ZZ-T001"],
            &["t", "unlink", "ZZ-T002", "link", "ZZ-T001"],
            &["t", "link", "ZZ-T002", "parent", "ZZ-T004"],
            &["t", "link", "ZZ-T002", "fixed_commit", "zz"],
            &["t", "link", "ZZ-T002", "wrong", "ZZ-T001"],
            &["t", "link", "ZZ-T002"],
            &["t", "files", "ZZ-T001", "a\\b.rs", "c.rs", "c.rs"],
            &["t", "files", "ZZ-T001", "d.rs", "--add"],
            &["t", "files", "ZZ-T001", "c.rs", "--remove"],
            &["t", "files", "ZZ-T001", "x.rs", "--remove"],
            &["t", "files", "ZZ-T001", "x,y"],
            &["t", "files", "ZZ-T001", "x", "--add", "--remove"],
        ],
    );
}

/// A stated difference: the JavaScript moves the ticket wherever the setting says.
#[test]
fn a_ticket_never_leaves_the_store_and_stays_as_it_was() {
    let home = home("outside");
    let store = home.join("store");
    small_store(&store);
    let config = store.join(".ai/config.yml");
    let text = std::fs::read_to_string(&config).expect("the settings");
    write(&config, &format!("{text}history:\n  archive_done_to: ../../out\n"));
    let side = Side::new(&home.join("new"), &store);
    let before = side.files();
    let said = side.rust(&lines(&[&["t", "status", "ZZ-T002", "done", "--human"]])[0]);
    assert_eq!((said.code, said.stdout.as_str()), (Some(1), ""));
    assert!(said.stderr.starts_with("t: archive_done_to in .ai/config.yml is '../../out'"), "{}", said.stderr);
    assert!(differing(&before, &side.files()).is_empty() && !home.join("new/out").exists());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn new_items_the_anchor_and_handoffs_are_the_same() {
    agrees(
        "new",
        &[
            &["t", "new", "bug", "The lamp flickers when the fridge starts"],
            &["t", "new", "bug", "The window rattles in a strong wind"],
            &["t", "new", "bug", "The window rattles in a strong wind", "--not-dup", "ZZ-T002, ZZ-T001", "--file", "ticket.md"],
            &["t", "new", "feature", "Café: $& \"lights\"!", "--priority", "low", "--description", "Words $1"],
            &["t", "new", "regression", "It broke"],
            &["t", "new", "regression", "It broke once more", "--regressed-from", "ZZ-T004", "--causing-commit", "abc1234"],
            &["t", "new", "decision", "x"],
            &["t", "new", "zebra", "x"],
            &["t", "new", "bug", "x", "--priority", "huge"],
            &["t", "new", "bug"],
            &["t", "new"],
            &["t", "note", "A note. With a second sentence", "--links", "ZZ-T001, ZZ-T002"],
            &["t", "note", "Long title", "--file", "draft.md"],
            &["t", "note"],
            &["t", "epic", "A big goal", "--body", "Why $& how", "--priority", "high"],
            &["t", "request", "An ask without a template"],
            &["t", "question", "Which colour?", "--answerable-by", "claude"],
            &["t", "question", "Which colour?", "--answerable-by", "bob"],
            &["t", "session", "three", "four"],
            &["t", "session", "five\nsix", "--append"],
            &["t", "session", "--fix", "two", "deux"],
            &["t", "session", "--fix", "zzz", "deux"],
            &["t", "session", "--drop", "one"],
            &["t", "session", "--replace"],
            &["t", "session", "--replace", "--file", "draft.md"],
            &["t", "session"],
            &["t", "uat", "--run", "the game", "--do", "jump"],
            &["t", "uat", "--run", "a screenshot", "--do", "look"],
            &["t", "uat", "--run", "x"],
            &["t", "--help"],
            &["t"],
            &["t", "zebra"],
            &["t", "note", "x", "--zebra"],
            &["t", "session", "--fix", "x"],
        ],
    );
}

/// The second project of the store stands for the kit: a fault or a wish aimed at it is a ticket. No two captures here share a
/// name: the JavaScript replaces the first of them, this program keeps both.
#[test]
fn captures_are_the_same() {
    let store = home("captures-store");
    small_store(&store);
    let window = store.join(".ai/tickets/ZZ-T002-window.md");
    let text = std::fs::read_to_string(&window).expect("the ticket");
    write(&window, &text.replace("uat-lapsed", "lapsed").replace("status: review", "status: done"));
    write(&store.join("other/.ai/config.yml"), "ids:\n  key: OG\n  pad: 3\nclassifications:\n  bug: { routes_to: tickets, priority: medium }\n  feature: { routes_to: backlog }\n");
    write(&store.join("other/.ai/tickets/OG-T001-lamp.md"), "---\nid: OG-T001\ntitle: The lamp flickers\ntype: bug\nstatus: todo\npriority: low\n---\n\n## Description\nA lamp.\n\n## History\n- [2026-01-01 10:00] (created) bug\n");
    let long = format!("a very long wish {}. And more", "word ".repeat(40));
    let said = lines(&[
        &["cap", "bug", "the door sticks again"],
        &["cap", "the cellar smells"],
        &["cap", "bug"],
        &["cap", "zebra", "stripes"],
        &["cap", "--done", "bug", "door: oiled"],
        &["cap", "--done", "Fixed --not-dup ZZ-T001 now"],
        &["cap", "--not-dup", "ZZ-T001, ZZ-T003", "feature", "a door for the roof"],
        &["cap", "a door --not-dup=ZZ-T001"],
        &["cap", "He said \"never paint the door red again\" today"],
        &["cap", "ann said the roof is ugly"],
        &["cap", "--file", "draft.md"],
        &["cap", "feature", "--file", "ticket.md"],
        &["cap", "two", "words", "--file", "draft.md"],
        &["cap", "--file", "missing.md"],
        &["cap", "--file"],
        &["cap", "the other-game window is dark"],
        &["cap", "project: og is dark"],
        &["cap", "--project", "OG", "bug", "The lamp flickers when the fridge starts"],
        &["cap", "--project", "OG", "bug", "The lamp flickers when the fridge starts!"],
        &["cap", "--project=other", "feature", "--not-dup", "OG-T001", &long],
        &["cap", "-p", "og", "just a thought"],
        &["cap", "og: bug", "the lamp hums"],
        &["cap", "og:", "a lamp"],
        &["cap", "og:"],
        &["cap", "door: it creaks"],
        &["cap", "--project", "nowhere", "x"],
        &["cap", "--project"],
        &["cap", "Café: $& «lights»"],
        &["cap", "topic"],
        &["cap", "topic", "The Doors!"],
        &["cap", "topic", "roofs"],
        &["cap", "topic", "…"],
        &["cap", "a thought with a topic"],
        &["cap", "topic", "three", "words"],
        &["cap", "a strong wind and the window rattles once more"],
        &["cap", "--help"],
        &["cap", "x", "--help"],
        &["cap"],
        &["cap", " "],
    ]);
    let found = differences(&store, &said, true, "captures");
    let _ = std::fs::remove_dir_all(&store);
    assert!(found.is_empty(), "{} differ:\n{}", found.len(), found.join("\n"));
}

#[test]
#[ignore = "needs a real store and its command lines"]
fn transcript_lines() {
    let given = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let text = std::fs::read_to_string(given("KIT_PARITY_LINES")).expect("the lines");
    let said: Vec<Vec<String>> = text.lines().map(|line| serde_json::from_str(line).expect("a list of words")).collect();
    let found = differences(Path::new(&given("KIT_PARITY_STORE")), &said, false, "said");
    assert!(found.is_empty(), "{} of {} lines, or files, differ:\n{}", found.len(), said.len(), found.join("\n"));
}
