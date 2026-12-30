//! `t decide`, `revise`, `sign`, `triage` and the edit of a decision's body.

use std::path::PathBuf;

use crate::side::Side;
use crate::{differences, home, lines, small_store, write};

/// The drafts repeat one another, so each says that it may.
const DECIDED: &str = "**Decision:** Paint the gate green. [restates-ok: a test]\n\n**Why:** it rusts.\n";
const HIS: &str = "**Maintainer:** \"The gate has to be green, like the hills.\"\n\n";

/// A store of decisions, captures and drafts. `front` and `body` make the draft `drafts/<name>.md`.
struct Store(PathBuf);

impl Store {
    fn new(name: &str) -> Store {
        let store = Store(home(&format!("{name}-store")));
        small_store(&store.0);
        for (id, title, clause) in [
            ("ZZ-D002", "Streets and highways are one deeply integrated road system: they always know about each other", "One system owns every road."),
            ("ZZ-D003", "Menus", "Everything at menu level can be overridden by the player in the settings screen."),
            ("ZZ-D004", "Test runs", "Cargo workspaces batch their test runs on a quiet machine."),
        ] {
            store.file(&format!(".ai/decisions/{id}-ruled.md"), &format!("---\nid: {id}\ntitle: {title}\nsummary: ruled\ndate: 2026-01-01\nsupersedes: \n---\n\n**Decision:** {clause}\n\n**Why:** because.\n"));
        }
        store
    }

    fn file(&self, rel: &str, text: &str) {
        write(&self.0.join(rel), text);
    }

    fn draft(&self, name: &str, front: &str, body: &str) {
        self.file(&format!("drafts/{name}.md"), &format!("---\n{front}\n---\n\n{body}"));
    }

    fn agrees(self, name: &str, said: &[&[&str]]) {
        let found = differences(&self.0, &lines(said), true, name);
        let _ = std::fs::remove_dir_all(&self.0);
        assert!(found.is_empty(), "{} differ:\n{}", found.len(), found.join("\n"));
    }
}

#[test]
fn a_draft_is_refused_alike() {
    let store = Store::new("refused");
    store.file("drafts/bare.md", DECIDED);
    store.file("drafts/empty.md", "");
    store.draft("untitled", "summary: s", DECIDED);
    store.draft("undecided", "title: a gate", "**Why:** x\n");
    store.draft("no-why", "title: a gate", "**Decision:** x\n");
    store.draft("dated", "title: a gate\ndate: 1/2/2026", DECIDED);
    store.draft("unquoted", "title: a gate\nsource: ann 2026-01-01", DECIDED);
    store.draft("rejected", "title: a gate", &format!("**Maintainer:** \"I don't understand the question\"\n\n{DECIDED}"));
    store.draft("unheld", "title: A shipped machine compiles to one loop", &format!("{HIS}{DECIDED}"));
    store.draft("same", "title: Streets and highways are one deeply integrated road system that always knows", DECIDED);
    store.draft("restates", "title: overridable", "**Decision:** Every default menu is overridable by the player from the settings screen.\n\n**Why:** x\n");
    store.draft("restates-no-reason", "title: overridable", "**Decision:** Every default menu is overridable by the player from the settings screen. [restates-ok: ]\n\n**Why:** x\n");
    store.draft("taken", "id: ZZ-D002\ntitle: a gate", DECIDED);
    store.draft("stale", "id: ZZ-D000\ntitle: a gate", DECIDED);
    store.draft("alien", "id: QQ-D900\ntitle: a gate", DECIDED);
    store.draft("no-id", "id: ZZ-Dx\ntitle: a gate", DECIDED);
    store.draft("signs-none", "title: a gate\nsigns: ZZ-T099", DECIDED);
    store.draft("amends-bad", "title: a gate\namends: ZZ-D002#x", DECIDED);
    store.draft("amends-none", "title: a gate\namends: ZZ-D099#1", DECIDED);
    store.draft("gate", "title: a gate", DECIDED);
    let drafts = [
        "bare", "empty", "untitled", "undecided", "no-why", "dated", "unquoted", "rejected", "unheld", "same", "restates", "restates-no-reason", "taken", "stale", "alien", "no-id", "signs-none", "amends-bad", "amends-none", "missing",
    ];
    let paths = drafts.map(|name| format!("drafts/{name}.md"));
    let refused: Vec<[&str; 4]> = paths.iter().map(|path| ["t", "decide", "--file", path]).collect();
    let mut said: Vec<&[&str]> = refused.iter().map(|line| line.as_slice()).collect();
    const GATE: &str = "drafts/gate.md";
    said.extend([
        &["t", "decide"] as &[&str],
        &["t", "decide", "drafts/gate.md"],
        &["t", "decide", "--file", GATE, "--ticket", "ZZ-T099"],
        &["t", "decide", "--file", GATE, "--ticket", "ZZ-T001", "--no-work", "both"],
        &["t", "decide", "--file", GATE, "--supersedes", "ZZ-D099"],
        &["t", "decide", "--file", GATE, "--amends", "ZZ-D099"],
        &["t", "decide", "--file", GATE, "--signs", "ZZ-T001,ZZ-T099"],
        &["t", "decide", "--file", GATE, "--from", "2026-01-01-0900"],
        // Something has to be written for the two to be compared.
        &["t", "decide", "--file", GATE],
    ]);
    store.agrees("refused", &said);
}

#[test]
fn a_draft_is_recorded_alike() {
    let store = Store::new("recorded");
    store.draft("gate", "title: \"The gate, painted\"\nsummary: it is green now\ndate: 2026-02-03\nsource: a study", &DECIDED.replace(" \n\n**Why", " **Why"));
    store.draft("words", "title: Café: $& «lights»! and a very long title that goes on for more than sixty-four letters", &format!("{DECIDED}\n- a list  \n"));
    store.draft("his", "title: The gate is green, one loop\nsummary: The gate is green. Shipped machines compile one loop.\nsource: ann", &format!("{HIS}**Decision:** The gate is green. Shipped machines compile one loop. **Why:** he said so. **Later:** none\n"));
    store.draft("asked-again", "title: The gate is green", "**Maintainer:** \"I don't understand the question\" [re-asked: \"The gate has to be green.\"]\n\n**Decision:** The gate is green.\n\n**Why:** x\n");
    store.draft("replaces", "title: Streets and highways are one deeply integrated road system that always knows\nsupersedes: ZZ-D002", DECIDED);
    store.draft("sharper", "title: Streets and highways are one deeply integrated road system that always knows more", DECIDED);
    store.draft("amends", "title: Menus of the shop\namends: ZZ-D003#1", "**Decision:** Every default menu is overridable by the player from the settings screen.\n\n**Why:** x\n");
    store.draft("cites", "title: overridable", "**Decision:** Every default menu is overridable by the player from the settings screen.\n\n**Relates:** ZZ-D003\n\n**Why:** x\n");
    store.draft("restates-ok", "title: overridable too", "**Decision:** Every default menu is overridable by the player from the settings screen. [restates-ok: adds the shop]\n\n**Why:** x\n");
    store.draft("claimed", "id: ZZ-D030\ntitle: a claimed number", DECIDED);
    store.draft("signs", "title: Work of the week\nsigns: ZZ-T001", DECIDED);
    store.draft("unsigned", "title: He signed off ZZ-T002 and ZZ-T099 and ZZ-T001", DECIDED);
    store.draft("built", "title: Built by one\nimplemented_by: ZZ-T001", DECIDED);
    store.file("drafts/crlf.md", &format!("---\ntitle: Line ends\nsummary: two\n---\n\n{DECIDED}").replace('\n', "\r\n"));
    store.file(".ai/inbox/2026-01-01-0900.md", "- [2026-01-01 09:00] he said \"green\"\n");
    store.file(".ai/inbox/2026-01-01-0900-b.md", "another\n");
    store.file(".ai/inbox/2026-01-02-1000-c.md", "a third\n");
    let at = |name: &str| format!("drafts/{name}.md");
    let [gate, words, his, asked, replaces, sharper, amends, cites, ok, claimed, signs, unsigned, built, crlf] =
        ["gate", "words", "his", "asked-again", "replaces", "sharper", "amends", "cites", "restates-ok", "claimed", "signs", "unsigned", "built", "crlf"].map(at);
    store.agrees(
        "recorded",
        &[
            &["t", "decide", "--file", &gate],
            &["t", "decide", "--file", &words, "--no-work", "a rule: $& only"],
            &["t", "decide", "--file", &his],
            &["t", "decide", "--file", &asked],
            &["t", "decide", "--file", &replaces],
            &["t", "decide", "--file", &sharper],
            &["t", "decide", "--file", &sharper, "--not-dup", "ZZ-D002,ZZ-D009, ZZ-D010"],
            &["t", "decide", "--file", &sharper, "--supersedes", "ZZ-D002 ZZ-D009,ZZ-D010 ZZ-D011"],
            &["t", "decide", "--file", &amends, "--amends", "ZZ-D002"],
            &["t", "decide", "--file", &cites],
            &["t", "decide", "--file", &ok],
            &["t", "decide", "--file", &claimed],
            &["t", "decide", "--file", &claimed],
            &["t", "decide", "--file", &signs, "--signs", "ZZ-T003 ZZ-T001,ZZ-T004", "--not-dup", "ZZ-D001"],
            &["t", "decide", "--file", &unsigned],
            &["t", "decide", "--file", &built, "--from", "2026-01-01-0900, 2026-01-02"],
            &["t", "decide", "--file", &crlf, "--from", "2026-01-0"],
            &["t", "decide", "--file", &crlf, "--ticket", "ZZ-T002"],
        ],
    );
}

/// The words most titles hold count for nothing in a store of enough decisions.
#[test]
fn a_store_of_many_decisions_is_searched_alike() {
    let store = Store::new("many");
    for n in 100..130 {
        let kind = if n % 2 == 0 { "alpha" } else { "beta" };
        store.file(&format!(".ai/decisions/ZZ-D{n}-x.md"), &format!("---\nid: ZZ-D{n}\ntitle: Terrain {kind} gamma{n} rule\nstatus: {}\n---\n\n**Decision:** Terrain {kind} keeps its layer {n} apart from gamma{n} lanterns.\n\n**Why:** x\n", if n == 104 { "superseded" } else { "" }));
    }
    store.draft("common", "title: Terrain alpha shader budget", DECIDED);
    store.draft("near", "title: Terrain beta gamma115 rule holds for terrain", DECIDED);
    store.draft("clause", "title: layers", "**Decision:** The gamma121 lanterns are apart from the layer 121 of terrain beta.\n\n**Why:** x\n");
    const LONG: &str = "Streets and highways are one deeply integrated road system joined by ramps, bridges, tunnels and roundabouts";
    store.file(".ai/decisions/ZZ-D050-roads.md", &format!("---\nid: ZZ-D050\ntitle: {LONG}\n---\n\n**Decision:** One system owns every road.\n\n**Why:** x\n"));
    store.draft("same", &format!("title: {LONG} again"), DECIDED);
    store.draft("same-replaces", &format!("title: {LONG} once more\nsupersedes: ZZ-D050"), DECIDED);
    let [same, replaces] = ["drafts/same.md", "drafts/same-replaces.md"];
    store.agrees(
        "many",
        &[
            &["t", "decide", "--file", "drafts/common.md"],
            &["t", "decide", "--file", "drafts/near.md"],
            &["t", "decide", "--file", "drafts/clause.md"],
            &["t", "decide", "--file", same],
            &["t", "decide", "--file", same, "--not-dup", "ZZ-D001"],
            &["t", "decide", "--file", same, "--not-dup", "ZZ-D001, ZZ-D050"],
            &["t", "decide", "--file", replaces],
            &["t", "decide", "--file", replaces, "--supersedes", "ZZ-D132 ZZ-D133 ZZ-D134"],
            &["t", "decide", "--file", same, "--supersedes", "ZZ-D050"],
        ],
    );
}

#[test]
fn a_decision_is_revised_and_edited_alike() {
    let store = Store::new("revised");
    store.file(".ai/decisions/ZZ-D005-crlf.md", &format!("---\nid: ZZ-D005\ntitle: Ends\nsupersedes: ZZ-D001 (the roof) ZZ-D002\n---\n\n{HIS}{DECIDED}").replace('\n', "\r\n"));
    store.file(".ai/decisions/ZZ-D006-bare.md", "no block\n");
    store.draft("front", "title: Menus, again\nsummary: s2\nsource: a study\nid: ZZ-D900\nstatus:", "");
    store.draft("whole", "summary: The gate is green. Shipped machines compile one loop.\ndate: 2026-05-06", &format!("{HIS}{DECIDED}"));
    store.draft("bad-date", "date: soon", "");
    store.draft("unheld", "title: A shipped machine compiles to one loop", "");
    store.file("drafts/short.md", "only words\n");
    store.file("drafts/body.md", DECIDED);
    store.file("drafts/rejected.md", &format!("**Maintainer:** \"I don't understand the question\"\n\n{DECIDED}"));
    store.agrees(
        "revised",
        &[
            &["t", "revise", "ZZ-D003", "--status-to", "accepted"],
            &["t", "revise", "ZZ-D003", "--status-to", "accepted"],
            &["t", "revise", "ZZ-D003", "--file", "drafts/front.md"],
            &["t", "revise", "ZZ-D003", "--file", "drafts/whole.md", "--status-to", "kept", "--promoted", "none (local)"],
            &["t", "revise", "ZZ-D003", "--summary", ""],
            &["t", "revise", "ZZ-D003", "--supersedes", "ZZ-D001,ZZ-D002"],
            &["t", "revise", "ZZ-D003", "--supersedes", "ZZ-D002", "--drop-supersedes", "ZZ-D001"],
            &["t", "revise", "ZZ-D003", "--drop-supersedes", "ZZ-D009"],
            &["t", "revise", "ZZ-D003", "--drop-supersedes", "all"],
            &["t", "revise", "ZZ-D003", "--supersedes", "ZZ-D002#1"],
            &["t", "revise", "ZZ-D003", "--supersedes", "ZZ-D003"],
            &["t", "revise", "ZZ-D003", "--supersedes", "ZZ-D099"],
            &["t", "revise", "ZZ-D003", "--amends", "ZZ-D002#1,ZZ-D001"],
            &["t", "revise", "ZZ-D003", "--amends", "ZZ-D002#1"],
            &["t", "revise", "ZZ-D003", "--amends", "ZZ-D003"],
            &["t", "revise", "ZZ-D003", "--amends", "x"],
            &["t", "revise", "ZZ-D003", "--ticket", "ZZ-T001"],
            &["t", "revise", "ZZ-D003", "--ticket", "ZZ-T099"],
            &["t", "revise", "ZZ-D003", "--no-work", "a rule $& only"],
            &["t", "revise", "ZZ-D003", "--no-work", "x", "--ticket", "ZZ-T001"],
            &["t", "revise", "ZZ-D005", "--drop-supersedes", "ZZ-D001"],
            &["t", "revise", "ZZ-D005", "--file", "drafts/unheld.md"],
            &["t", "revise", "ZZ-D005", "--summary", "Shipped machines compile one loop."],
            &["t", "revise", "ZZ-D005", "--file", "drafts/body.md"],
            &["t", "revise", "ZZ-D005", "--file", "drafts/rejected.md"],
            &["t", "revise", "ZZ-D005", "--file", "drafts/short.md"],
            &["t", "revise", "ZZ-D005", "--file", "drafts/bad-date.md"],
            &["t", "revise", "ZZ-D005", "--file", "drafts/missing.md"],
            &["t", "revise", "ZZ-D006", "--status-to", "x"],
            &["t", "revise", "ZZ-D005"],
            &["t", "revise", "ZZ-D099", "--status-to", "x"],
            &["t", "revise", "ZZ-T001", "--status-to", "x"],
            &["t", "revise"],
            &["t", "edit", "ZZ-D003", "--section", "Body", "--file", "drafts/body.md"],
            &["t", "edit", "ZZ-D003", "--section", "body", "--file", "drafts/rejected.md"],
            &["t", "edit", "ZZ-T001", "--section", "Body", "--file", "drafts/rejected.md"],
        ],
    );
}

#[test]
fn tickets_are_signed_and_captures_triaged_alike() {
    let store = Store::new("signed");
    store.file(".ai/inbox/2026-01-01-0900.md", "(bug) The door sticks. And it creaks\n\nMore words $&.\n");
    store.file(".ai/inbox/2026-01-01-0901.md", "a wish with no kind\n");
    store.file(".ai/inbox/2026-01-01-0902.md", "(zebra) stripes\n");
    store.file(".ai/inbox/2026-01-01-0903.md", "(feature)\n## Acceptance Criteria\n- [ ] it opens\n");
    store.file(".ai/inbox/triaged/2026-01-01-0800.md", "(bug) old\n");
    store.agrees(
        "signed",
        &[
            &["t", "sign", "ZZ-D002", "ZZ-T001,ZZ-T003", "ZZ-T004"],
            &["t", "sign", "ZZ-D002", "ZZ-T001"],
            &["t", "sign", "ZZ-D003", "ZZ-T001"],
            &["t", "sign", "ZZ-D002", "ZZ-T001", "ZZ-T099"],
            &["t", "sign", "ZZ-D002", ","],
            &["t", "sign", "ZZ-D099", "ZZ-T001"],
            &["t", "sign", "ZZ-T001", "ZZ-T001"],
            &["t", "sign", "ZZ-D002"],
            &["t", "sign"],
            &["t", "triage", "2026-01-01-0900"],
            &["t", "triage", "2026-01-01-0900"],
            &["t", "triage", "2026-01-01-0901.md"],
            &["t", "triage", "2026-01-01-0901.md", "--type", "feature", "--title", " A wish ", "--priority", "low"],
            &["t", "triage", ".ai/inbox/2026-01-01-0902.md"],
            &["t", "triage", ".ai/inbox/2026-01-01-0902.md", "--skip"],
            &["t", "triage", "2026-01-01-0903"],
            &["t", "triage", ".ai/inbox/triaged/2026-01-01-0800.md"],
            &["t", "triage"],
        ],
    );
}

/// The decisions of a real store as drafts of new ones, as the new text of others, and signing work, and its captures made
/// tickets. `KIT_PARITY_STORE` is a folder that holds a copy of the store's `.ai` and nothing else, `KIT_PARITY_PART` which of
/// how many parts, as `1/8`. An anchor that grows past the lines `t_session/archive.rs` keeps differs on purpose: the
/// JavaScript moves no entry to the archive.
#[test]
#[ignore = "needs a copy of a real store"]
fn real_decisions_are_taken_alike() {
    const TAKEN: usize = 30;
    let given = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let (store, part) = (PathBuf::from(given("KIT_PARITY_STORE")), given("KIT_PARITY_PART"));
    let (part, parts) = part.split_once('/').map(|(part, of)| (part.parse::<usize>().unwrap(), of.parse::<usize>().unwrap())).expect("a part");
    let named = |folder: &str| {
        let mut names: Vec<String> = std::fs::read_dir(store.join(".ai").join(folder)).expect("a store").flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
        names.retain(|name| name.ends_with(".md") && name.split('-').count() > 2);
        names.sort();
        names
    };
    let id = |name: &str| name.splitn(3, '-').take(2).collect::<Vec<_>>().join("-");
    let (decisions, tickets, captures) = (named("decisions"), named("tickets"), named("inbox"));
    let drafts = home(&format!("drafts-{part}"));
    let mut said: Vec<Vec<String>> = Vec::new();
    for (at, name) in decisions.iter().enumerate().skip(part - 1).step_by(parts).take(TAKEN) {
        let text = std::fs::read_to_string(store.join(".ai/decisions").join(name)).expect("a decision");
        let own_id = text.lines().find(|line| line.starts_with("id:")).unwrap_or_default().to_string();
        let file = drafts.join(name);
        // An earlier body is quoted under another title: what is new to the store differs from it.
        write(&file, &text.replacen(&format!("{own_id}\n"), "", 1));
        let (file, other) = (file.to_string_lossy().into_owned(), id(&decisions[(at + 1) % decisions.len()]));
        let line = |words: &[&str]| words.iter().map(|word| (*word).to_string()).collect::<Vec<_>>();
        said.push(line(&["t", "decide", "--file", &file]));
        said.push(line(&["t", "decide", "--file", &file, "--not-dup", &id(name), "--signs", &id(&tickets[at % tickets.len()])]));
        said.push(line(&["t", "revise", &other, "--file", &file]));
        said.push(line(&["t", "edit", &id(name), "--section", "Body", "--file", &file]));
        said.push(line(&["t", "sign", &id(name), &id(&tickets[at * 3 % tickets.len()]), &id(&tickets[at * 7 % tickets.len()])]));
        if let Some(capture) = captures.get(at) {
            said.push(line(&["t", "triage", capture]));
            said.push(line(&["t", "triage", capture, "--type", "feature"]));
        }
    }
    let found = differences(&store, &said, false,&format!("real-{part}"));
    let _ = std::fs::remove_dir_all(&drafts);
    assert!(found.is_empty(), "{} of {} lines, or files, differ:\n{}", found.len(), said.len(), found.join("\n"));
}

/// The decision stays when its line cannot go onto the anchor. Why it cannot is told in the system's words, which Node has its
/// own for.
#[test]
fn a_decision_outlives_an_anchor_that_cannot_be_written() {
    let store = Store::new("no-anchor");
    let _ = std::fs::remove_file(store.0.join(".ai/SESSION.md"));
    store.file(".ai/SESSION.md/inside", "x\n");
    store.draft("gate", "title: a gate", DECIDED);
    let home = home("no-anchor");
    let (old, new) = (Side::new(&home.join("old"), &store.0), Side::new(&home.join("new"), &store.0));
    let reason = regex::Regex::new(r"(is missing|note failed) \(.*\)\. ").expect("a pattern");
    for words in lines(&[&["t", "decide", "--file", "drafts/gate.md"], &["t", "revise", "ZZ-D003", "--status-to", "x"]]) {
        let [node, rust] = [old.node(&words), new.rust(&words)].map(|said| (said.stdout, reason.replace(&said.stderr, "$1. ").into_owned(), said.code));
        assert!(node.1.starts_with("ACTION REQUIRED") && node.2 == Some(0), "{node:?}");
        assert_eq!(node, rust);
    }
    let decided = |side: &Side| side.files().into_iter().filter(|(name, _)| name.contains("decisions")).collect::<Vec<_>>();
    assert_eq!(decided(&old), decided(&new));
    let _ = std::fs::remove_dir_all(&store.0);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_framework_without_a_key_is_told_alike() {
    let store = Store::new("no-key");
    store.file("rapid-game/rust/x", "");
    store.file("rapid-game/.ai/config.yml", "classifications:\n  bug: { routes_to: tickets }\n");
    store.draft("shared", "title: The shared crate owns the gate", DECIDED);
    store.agrees("no-key", &[&["t", "decide", "--file", "drafts/shared.md"]]);
}

#[test]
fn a_framework_decision_is_mirrored_alike() {
    for has_template in [false, true] {
        let store = Store::new("mirrored");
        store.file("rapid-game/rust/x", "");
        store.file("rapid-game/.ai/config.yml", "ids:\n  key: RG\n  pad: 3\nclassifications:\n  bug: { routes_to: tickets }\n  chore: { routes_to: tickets }\n");
        if has_template {
            store.file("rapid-game/.ai/tickets/_TEMPLATE.md", "---\nid: KEY-T000\ntitle: <title>\ntype: bug\nstatus: open # x\npriority: medium\nlabels: []\nlinks: []\ncreated: <now>\n---\n\n## Description\n<what and why>\n");
        }
        store.draft("shared", "title: The shared crate owns the gate\nsummary: moves into rg-gate\ndate: 2026-02-03", DECIDED);
        store.draft("own", "title: The gate is ours", DECIDED);
        store.draft("promoted", "title: The framework owns the lamp\npromoted: RG-T001", DECIDED);
        store.agrees(
            "mirrored",
            &[&["t", "decide", "--file", "drafts/shared.md"], &["t", "decide", "--file", "drafts/own.md"], &["t", "decide", "--file", "drafts/promoted.md"], &["t", "revise", "RG-D001", "--status-to", "x"]],
        );
    }
}
