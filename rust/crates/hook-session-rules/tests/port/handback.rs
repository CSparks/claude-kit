use hook_session_rules::handback::{reconcile_handbacks, Item, Options};
use hook_session_rules::successor::{dispatched_tickets, handoff_closed, handoff_lines};
use hook_session_rules::Host;
use kit_base::Env;
use kit_broker::slots::iso_time::iso_string;
use kit_store::dispatch::Row;
use serde_json::{json, Value};

use crate::support::{env_in, kit_root, node, TempDir, NOW_MS};

const MINUTE_MS: i64 = 60_000;
const SESSION: &str = "sess-handback";

fn at(minutes_ago: i64) -> String {
    iso_string(NOW_MS - minutes_ago * MINUTE_MS)
}

fn id(n: u32) -> String {
    format!("a{n:07x}c5f6a7b8c")
}

fn ticket(n: u32) -> String {
    format!("KIT-T9{n:02}")
}

struct Fixture {
    dir: TempDir,
    env: Env,
    root: String,
    rows: Vec<Value>,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = TempDir::new("handback");
        let env = env_in(&dir);
        let root = dir.path("repo");
        Fixture { dir, env, root, rows: Vec::new() }
    }

    fn write(&self, below: &str, text: &str) -> String {
        self.dir.write(&format!("repo/{below}"), text)
    }

    fn ticket(&self, n: u32, status: &str, notes: &str) {
        self.write(&format!(".ai/tickets/{}-x.md", ticket(n)), &format!("---\nid: {}\nstatus: {status}\n---\n\n## Notes\n{notes}", ticket(n)));
    }

    fn row(&mut self, n: u32, status: &str, extra: Value) {
        let mut row = json!({ "ts": at(60), "firstSeen": at(200), "id": id(n), "scope": "implementer", "model": "claude-sonnet-5-5", "status": status, "task": "work", "tickets": [ticket(n)] });
        row.as_object_mut().expect("object").extend(extra.as_object().cloned().unwrap_or_default());
        self.rows.push(row);
    }

    fn rows(&self) -> Vec<Row> {
        self.rows.iter().filter_map(|r| r.as_object().cloned()).collect()
    }

    fn reconcile(&self, auto_ack: bool) -> Vec<Item> {
        let collapse = |lines: &[&str]| lines.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        let kit = kit_root();
        let options = Options { host: Host { env: &self.env, kit_root: &kit }, now_ms: NOW_MS, session_id: SESSION, auto_ack, collapse: &collapse, ladder: None };
        reconcile_handbacks(&self.root, &self.rows(), &options).expect("reconciles")
    }
}

fn handoff(n: u32, next: &str) -> String {
    format!("\n### Handoff {}\n- Jobs: none\n- State: patch drafted\n- Next: {next}\n- Files: a.mjs\n", id(n))
}

/// One roster row and ticket per way a worker's work is left open, or is not.
fn every_case() -> Fixture {
    let mut f = Fixture::new();
    let mut finished = String::new();
    let mut ledger = String::new();
    let line = |job: &str, ago: i64, verdict: &str, agent: &str, n: u32| {
        let landed = if verdict == "landed" { " landed=0123456789abcdef" } else { "" };
        format!("{} {job} {verdict}{agent} ticket={}{landed}\n", at(ago), ticket(n))
    };
    let submitted = |job: &str, n: u32, ago: i64| format!("{}\n", json!({ "id": job, "agent": id(n), "ticket": ticket(n), "submittedAt": at(ago) }));
    for n in 1..=20 {
        f.ticket(n, "doing", "");
    }
    // 1: a landed result nobody picked up, its result file present. 2: the same, resumable from this session, file purged.
    for n in [1, 2] {
        ledger += &submitted(&format!("j-{n}"), n, 90);
        finished += &line(&format!("j-{n}"), 30, "landed", &format!(" agent={}", id(n)), n);
    }
    f.row(1, "done", json!({}));
    f.write("target/broker/results/j-1.json", "{}");
    let transcript = f.dir.write(&format!("repo/sessions/{SESSION}/tasks/out.output"), "");
    f.row(2, "done", json!({ "outputFile": transcript }));
    // 3 dead with no Handoff, 4 retired with a Handoff.
    f.row(3, "killed", json!({}));
    f.ticket(4, "doing", &handoff(4, "submit it"));
    f.row(4, "done", json!({}));
    // 5 lost with a kept copy, 6 lost without, 7 lost with no ticket, 8 submitted seconds ago, 9 still queued.
    for n in [5, 6, 8, 9] {
        ledger += &submitted(&format!("j-{n}"), n, if n == 8 { 0 } else { 90 });
        f.row(n, "done", json!({}));
    }
    ledger += &format!("{}\n", json!({ "id": "j-7", "agent": id(7), "ticket": null, "submittedAt": at(90) }));
    f.row(7, "error", json!({ "tickets": [] }));
    f.write("target/broker/submitted/j-5.json", "{}");
    f.write("target/broker/lanes/l2/queue/j-9.json", "{}");
    // 10 queued behind an ended worker, 11 behind a running one.
    let mut queued = String::new();
    for (n, blocker) in [(10, id(3)), (11, id(20))] {
        f.ticket(n, "doing", &handoff(n, "submit it"));
        f.row(n, "done", json!({}));
        queued += &format!("{}\n", json!({ "id": format!("q-{n}"), "ts": at(10), "tickets": [ticket(n)], "blockedBy": blocker, "brief": "redo the thing ".repeat(40) }));
    }
    f.row(20, "in-flight", json!({ "tickets": [] }));
    f.write(".ai/queued-dispatch.jsonl", &queued);
    // 12 resumed and silent, 13 resumed and covered, 14 Next says stop, 15 closed ticket, 16 cited by a later dispatch.
    for n in [12, 13] {
        f.ticket(n, "doing", &handoff(n, "submit it"));
        f.row(n, "done", json!({}));
    }
    let reopens = [
        json!({ "ts": at(45), "agent": id(12), "tickets": [ticket(12)], "handoffs": {} }),
        json!({ "ts": at(90), "agent": id(13), "tickets": [ticket(13)], "handoffs": { ticket(13): 1 } }),
    ];
    f.write(".ai/reopened.jsonl", &reopens.iter().map(|r| format!("{r}\n")).collect::<String>());
    f.ticket(14, "doing", &handoff(14, "none, stop here"));
    f.row(14, "done", json!({}));
    f.ticket(15, "review", &handoff(15, "submit it"));
    f.row(15, "done", json!({}));
    f.row(16, "killed", json!({}));
    f.row(19, "in-flight", json!({ "firstSeen": at(1), "tickets": [ticket(16)] }));
    // 17 an untagged finished job the latest owner claims, 18 a brief citing two tickets, one naming the agent.
    finished += &line("j-17", 30, "failed", " agent=-", 17);
    f.row(17, "done", json!({}));
    f.ticket(18, "doing", &format!("\nnote by {}\n", &id(18)[..8]));
    f.row(18, "killed", json!({ "tickets": [ticket(18), ticket(3)], "task": "two things" }));
    f.write("target/broker/finished.log", &finished);
    f.write("target/broker/submissions.jsonl", &ledger);
    let store = kit_store::cache::testing::hydrated(&f.root);
    f.env.set("CLAUDE_KIT_DB", store.get("CLAUDE_KIT_DB").expect("the fixture database"));
    f
}

fn as_json(item: &Item) -> Value {
    json!({
        "kind": item.kind, "key": item.key, "step": item.step, "agent": item.agent, "scope": item.scope, "ticket": item.ticket, "job": item.job,
        "verdict": item.verdict, "landed": item.landed, "purged": item.purged, "text": item.text, "retired": item.retired,
    })
}

const RECONCILE: &str = "const m = await lib('hooks/lib/handback.mjs'); const s = await lib('hooks/lib/successor.mjs'); \
    return { items: m.reconcileHandbacks(input.root, input.rows, { nowMs: input.now, sessionId: input.session, autoAck: false }).map((i) => ({ kind: i.kind, key: i.key, step: i.step, agent: i.agent, \
    scope: i.scope ?? null, ticket: i.ticket ?? null, job: i.job ?? null, verdict: i.verdict ?? null, landed: i.landed ?? null, purged: !!i.purged, text: i.text, retired: i.retired })), \
    successors: input.rows.map((r) => [s.dispatchedTickets(r), r.tickets.map((t) => [s.handoffLines(input.root, t, r.id), s.handoffClosed(input.root, t, r.id)])]) };";

#[test]
fn every_kind_of_open_work_reads_as_the_javascript_reads_it() {
    let f = every_case();
    let items = f.reconcile(false);
    let found: Vec<(&str, &str, &str)> = items.iter().map(|i| (i.kind, i.step, i.ticket.as_deref().unwrap_or(""))).collect();
    for wanted in [
        ("result-ready", "ack", "KIT-T901"),
        ("result-ready", "reopen", "KIT-T902"),
        ("dead", "fresh-worker", "KIT-T903"),
        ("successor", "successor", "KIT-T904"),
        ("job-lost", "resubmit", "KIT-T905"),
        ("job-lost", "fresh-worker", "KIT-T906"),
        ("job-lost", "unrecoverable", ""),
        ("successor", "dispatch-queued", "KIT-T910"),
        ("successor", "queued", "KIT-T911"),
        ("reopened", "reopened-silent", "KIT-T912"),
        ("result-ready", "fresh-worker", "KIT-T917"),
        ("dead", "fresh-worker", "KIT-T918"),
    ] {
        assert!(found.contains(&wanted), "{wanted:?} missing from {found:?}");
    }
    for closed in ["KIT-T908", "KIT-T909", "KIT-T913", "KIT-T914", "KIT-T915", "KIT-T916"] {
        assert!(found.iter().all(|(_, _, t)| *t != closed), "{closed} is not open: {found:?}");
    }

    let rows = f.rows();
    let successors: Vec<Value> = rows
        .iter()
        .map(|r| {
            let id = r["id"].as_str().expect("id");
            let per: Vec<Value> = r["tickets"]
                .as_array()
                .expect("tickets")
                .iter()
                .filter_map(Value::as_str)
                .map(|t| json!([handoff_lines(&f.env, &f.root, t, id).expect("lines"), handoff_closed(&f.env, &f.root, t, id).expect("closed")]))
                .collect();
            json!([dispatched_tickets(r), per])
        })
        .collect();
    let theirs = node(&f.dir, &f.env, RECONCILE, &json!({ "root": f.root, "rows": f.rows, "now": NOW_MS, "session": SESSION }));
    assert_eq!(json!(items.iter().map(as_json).collect::<Vec<_>>()), theirs["items"]);
    assert_eq!(json!(successors), theirs["successors"]);
}

#[test]
fn a_ticket_archived_behind_the_database_leaves_the_others_judged() {
    let f = every_case();
    let folder = format!("{}/.ai/tickets", f.root);
    for entry in std::fs::read_dir(&folder).expect("tickets").flatten() {
        if entry.file_name().to_string_lossy().starts_with("KIT-T904") {
            std::fs::remove_file(entry.path()).expect("moved");
        }
    }
    let items = f.reconcile(false);
    assert!(items.iter().any(|i| i.ticket.as_deref() == Some("KIT-T903")), "the other tickets are still read");
    assert_eq!(handoff_closed(&f.env, &f.root, "KIT-T904", &id(4)), Ok(false));
}

#[test]
fn a_resumed_agent_still_writing_owes_nothing_for_its_run_or_its_handoff() {
    let mut f = every_case();
    // 1 has a run nobody picked up, 4 only its Handoff.
    let resumed = [id(1), id(4)];
    for row in f.rows.iter_mut().filter(|r| resumed.iter().any(|agent| r["id"] == *agent)) {
        row["resumedAt"] = json!(at(5));
    }
    let before = f.reconcile(false);
    assert!(before.iter().any(|i| i.agent == resumed[0]), "with no transcript written lately it is still open");
    for agent in &resumed {
        f.dir.write(&format!("home/projects/p/s/subagents/agent-{agent}.jsonl"), "{}\n");
    }
    f.env = {
        let mut fresh = env_in(&f.dir);
        fresh.set("CLAUDE_KIT_DB", f.env.get("CLAUDE_KIT_DB").expect("the fixture database"));
        fresh
    };
    let after = f.reconcile(false);
    assert!(after.iter().all(|i| !resumed.contains(&i.agent)), "{after:?}");
}

#[test]
fn an_ack_clears_an_item_and_a_missing_root_is_silent() {
    let f = every_case();
    f.write("target/broker/finished.ack", &format!("{} j-1 orchestrator\n", at(0)));
    assert!(f.reconcile(false).iter().all(|i| i.job.as_deref() != Some("j-1")));
    let empty = Fixture::new();
    assert!(empty.reconcile(true).is_empty());
}
