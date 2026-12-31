//! The sections that read the database beside the in-flight list: mentions, asked-again, directives, trails, topics.

mod common;

use common::{Fixture, NOW, PATIENT};
use hook_core::Check;
use hook_orient::live::{still_live, Agent};
use hook_orient::store_lists::kit_bugs;
use hook_orient::Orient;

/// The kit's own store in place of the machine's, read into a database of its own.
#[test]
fn a_kit_ticket_closed_since_the_last_start_is_not_listed_again() {
    let fixture = Fixture::new("items-kit-bugs");
    let ticket = |id: &str, status: &str, labels: &str, priority: &str| {
        let text = format!("---\nid: {id}\ntype: bug\ntitle: \"the {id} fault\"\nstatus: {status}\npriority: {priority}\nlabels: [{labels}]\n---\nbody\n");
        fixture.dir.write(&format!("repo/.ai/tickets/{id}-a.md"), &text);
    };
    ticket("TS-T001", "todo", "kit-bug", "high");
    ticket("TS-T002", "todo", "kit-feature, kit-queue", "critical");
    ticket("TS-T003", "todo", "docs", "critical");
    ticket("TS-T004", "doing", "kit-bug", "critical");
    let listed = || {
        let call = fixture.call().env("CLAUDE_KIT_DB", &hydrated(&fixture, "repo")).env("CLAUDE_KIT_BUG_STORE", &fixture.dir.path("repo")).build();
        let mut ctx = hook_orient::Ctx::new(&call, &NOW);
        kit_bugs(&mut ctx);
        assert_eq!(call.env.starts(), 0);
        ctx.out.into_iter().filter(|line| line.contains(" fault")).collect::<Vec<_>>()
    };
    assert_eq!(listed(), ["  TS-T002 [critical] — the TS-T002 fault", "  TS-T001 [high] — the TS-T001 fault"]);
    ticket("TS-T002", "done", "kit-feature", "critical");
    assert_eq!(listed(), ["  TS-T001 [high] — the TS-T001 fault"]);
}

#[test]
fn an_agent_of_an_old_census_is_live_only_within_the_limit() {
    let agent = |id: &str, idle_min: i64| Agent {
        id: id.into(),
        project: "p".into(),
        kind: "k".into(),
        model: "opus".into(),
        job: String::new(),
        row: String::new(),
        idle_min,
        description: String::new(),
        excluded: false,
        flags: Vec::new(),
    };
    let left = still_live(vec![agent("a", 2), agent("b", 60)], 40 * 60_000);
    assert_eq!(left.iter().map(|a| (a.id.as_str(), a.idle_min)).collect::<Vec<_>>(), [("a", 42)]);
}

fn item(fixture: &Fixture, file: &str, front: &str, body: &str) {
    fixture.dir.write(&format!("repo/.ai/{file}"), &format!("---\n{front}\n---\n\n{body}\n"));
}

/// The database of the store at `folder` of the fixture.
fn hydrated(fixture: &Fixture, folder: &str) -> String {
    kit_store::cache::testing::hydrated(&fixture.dir.path(folder)).get("CLAUDE_KIT_DB").unwrap_or("").to_string()
}

#[test]
fn what_the_tickets_say_is_put_before_the_session() {
    let fixture = Fixture::new("orient-items");
    fixture.dir.write("repo/.ai/config.yml", "ids:\n  key: \"TS\"\n");
    item(
        &fixture,
        "tickets/TS-T001-work.md",
        "id: TS-T001\ntitle: \"The work in hand\"\ntype: task\nstatus: doing\nlinks: [TS-D001]",
        "## History\n- [2026-01-01 10:00] (comment) @chris: @claude look at this",
    );
    item(&fixture, "tickets/TS-T002-again.md", "id: TS-T002\ntitle: \"Asked twice\"\ntype: task\nstatus: todo\nasked: 2", "Text.");
    item(
        &fixture,
        "decisions/TS-D001-rule.md",
        "id: TS-D001\ntitle: \"The rule\"\nstatus: accepted\ndirective: true\nenforced_by:\n  - tests/missing.rs\ndate: 2026-01-01",
        "Kept by a test.",
    );
    fixture.git(&["init", "-q"]);
    let db = hydrated(&fixture, "repo");
    // The rules apart, so the fitting cuts nothing asserted here.
    let call = fixture.call().env("CLAUDE_KIT_DB", &db).env("CLAUDE_KIT_RULES_APART", "1").build();
    let orient = Orient { facts: &NOW, wait: PATIENT };
    // The second start has every background answer.
    let _ = orient.run(&call);
    let answer = orient.run(&call).expect("a start passes");
    let text = answer.printed.clone();
    assert!(!text.is_empty(), "{answer:?}");
    for expected in [
        "--- UNREAD @claude mentions (1) — comments addressed to you; ack to clear ---\n  TS-T001#1 [2026-01-01 10:00] @chris: @claude look at this\n  ack once read: t ack <id>#<n> --agent claude",
        "tickets asked for again (raise to the maintainer; a repeat ask is not a signed bill) ---\n  TS-T002 — asked 2x — Asked twice",
        "--- DIRECTIVES WITHOUT A TEST (a directive stays true only while a test enforces it) ---\n  TS-D001 — The rule — enforced_by names tests that do not exist: tests/missing.rs",
        "    trail TS-T001:\n      TS-D001 (decisions, via link) — The rule ✎",
    ] {
        assert!(text.contains(expected), "missing:\n{expected}\nin:\n{text}");
    }
}

#[test]
fn a_session_with_no_store_names_the_topics_of_the_catch_all() {
    let fixture = Fixture::new("orient-topics");
    fixture.dir.write("catch/.ai/config.yml", "ids:\n  key: \"UB\"\n");
    fixture.dir.write("loose/.keep", "");
    fixture.dir.write("catch/.ai/inbox/2026-02-03-1200-a.md", "---\nid: UB-I001\n---\n\ntopic: gardens\nWater them.\n");
    let db = hydrated(&fixture, "catch");
    let loose = serde_json::json!({ "hook_event_name": "SessionStart", "source": "startup", "session_id": "s1", "cwd": fixture.dir.path("loose") });
    let call = fixture.call_of(loose).env("CLAUDE_KIT_UNBOUNDED_AI", &fixture.dir.path("catch/.ai")).env("CLAUDE_KIT_DB", &db).build();
    let text = Orient { facts: &NOW, wait: PATIENT }.run(&call).expect("a start passes").printed;
    assert!(text.contains("topics: gardens (1, 2026-02-03)   [q topics]"), "{text}");
}
