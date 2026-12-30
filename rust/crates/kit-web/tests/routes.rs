//! The answers the page is made of, and its changes from the request to the store and back.

mod common;

use std::io::{BufRead, BufReader};

use common::{Client, Store};
use serde_json::{json, Value};

const TICKETS: &str = "/api/projects/TST/tickets";

fn column(rows: &Value, name: &str) -> Vec<String> {
    rows.as_array().unwrap().iter().map(|row| row[name].as_str().unwrap().to_string()).collect()
}

fn ticket(client: &Client, id: &str) -> Value {
    client.get(&format!("{TICKETS}/{id}")).data()
}

#[test]
fn projects_and_their_tickets_are_listed() {
    let store = Store::new("lists");
    let served = store.serve();
    let client = &served.client;
    let projects = client.get("/api/projects").data();
    assert_eq!(column(&projects, "key"), ["TST", "AWY"]);
    let own = &projects[0];
    assert_eq!((&own["displayName"], &own["openCount"], &own["reviewCount"]), (&json!("Fixture Proj"), &json!(5), &json!(1)));
    assert_eq!((&own["types"], &own["lastActivity"]), (&json!(["feature"]), &json!("2026-07-23T10:00")));
    assert_eq!(projects[1]["displayName"], "Away \"Notes\"");

    let all = client.get(TICKETS).data();
    assert_eq!(column(&all, "id"), ["TST-T001", "TST-T002", "TST-T003", "TST-T005", "TST-T006"]);
    assert!(all[4]["title"].as_str().unwrap().ends_with("the text does until its end."));
    assert_eq!(column(&client.get("/api/projects/tst/tickets?status=review").data(), "id"), ["TST-T006"]);
    assert_eq!(column(&client.get("/api/projects/TST/questions").data(), "id"), ["TST-Q001"]);
    assert_eq!(client.get("/api/projects/TST/inbox").json()["meta"], json!({ "count": 1, "store": "inbox" }));
    for hours in ["0", "169", "1.5", "x", "-1"] {
        assert_eq!(client.get(&format!("{TICKETS}?closedWithinHours={hours}")).status, 400, "{hours}");
    }
    assert_eq!(client.get("/api/projects/ZZZ/tickets").refused(), (404, "not_found".into()));
    assert_eq!(client.get("/api/projects/TST/tickets/TST-T999").refused(), (404, "not_found".into()));
    assert_eq!(client.get("/api/projects/AWY/tickets/TST-T001").status, 404);
}

#[test]
fn a_window_of_hours_adds_what_closed_in_it() {
    let store = Store::new("window");
    let stamp = |hours: i64| {
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64 - hours * 3_600_000;
        kit_store::js::iso_string(at)[..16].replace('T', " ")
    };
    let done = |number: u8, status: &str, history: String| {
        let folder = if status == "done" { "tickets/archive" } else { "tickets" };
        let text = format!("---\nid: TST-T01{number}\ntitle: t\ntype: feature\nstatus: {status}\npriority: high\n---\n\n## History\n{history}");
        store.write(&format!("repos/fixture-proj/.ai/{folder}/TST-T01{number}-x.md"), &text);
    };
    let closed = |hours: i64| format!("- [{}] (status) review → done\n", stamp(hours));
    done(1, "done", closed(1));
    done(2, "done", closed(30));
    done(3, "done", String::new());
    done(4, "doing", closed(2) + &format!("- [{}] (status) done → doing\n", stamp(1)));
    done(5, "done", closed(50) + &closed(3));
    let served = store.serve();
    let answer = served.client.get(&format!("{TICKETS}?closedWithinHours=24"));
    let found = answer.data();
    let ids = column(&found, "id");
    assert_eq!(ids[ids.len() - 3..], ["TST-T011", "TST-T014", "TST-T015"]);
    assert_eq!(answer.json()["meta"]["closedWithinHours"], 24);
    let by_id = |id: &str| found.as_array().unwrap().iter().find(|one| one["id"] == id).unwrap().clone();
    assert_eq!(by_id("TST-T015")["closedAt"], format!("{}:00Z", stamp(3).replace(' ', "T")));
    assert!(by_id("TST-T014").get("closedAt").is_none() && by_id("TST-T014")["status"] == "doing");
    assert_eq!(column(&served.client.get(&format!("{TICKETS}?closedWithinHours=24&status=done")).data(), "id"), ["TST-T011", "TST-T015"]);
}

#[test]
fn a_comment_reaches_whom_it_calls_until_it_is_read() {
    let store = Store::new("comment");
    let served = store.serve();
    let client = &served.client;
    let posted = client.post(&format!("{TICKETS}/TST-T001/comments"), json!({ "text": "please review @bob", "author": "user" }));
    assert_eq!((posted.status, posted.data()), (201, json!({ "id": "TST-T001", "ref": "TST-T001#1", "ordinal": 1, "mentions": ["bob"], "spilled": false })));
    let seen = client.get(&format!("{TICKETS}/TST-T001?agent=bob")).data();
    assert_eq!((&seen["comments"][0]["text"], &seen["comments"][0]["unread"]), (&json!("please review @bob"), &json!(true)));
    assert_eq!(client.post(&format!("{TICKETS}/TST-T001/comments"), json!({ "text": " " })).refused(), (400, "bad_request".into()));

    let unread = |agent: &str| client.get(&format!("/api/mentions?agent={agent}")).data();
    assert_eq!(unread("BOB")["unreadCount"], 1);
    let ack = |body: Value| client.post("/api/mentions/ack", body);
    assert_eq!(ack(json!({ "projectKey": "TST", "ref": "TST-T001#1", "agent": "bob" })).data()["already"], false);
    let after = unread("bob");
    assert_eq!((&after["unreadCount"], &after["mentions"][0]["unread"], &after["projects"][0]["total"]), (&json!(0), &json!(false), &json!(1)));
    assert_eq!(ack(json!({ "projectKey": "AWY", "ref": "AWY-T001#1" })).refused(), (409, "not_writable".into()));
    assert_eq!(ack(json!({ "projectKey": "TST", "ref": "TST-T001#9", "agent": "bob" })).refused(), (400, "ack_failed".into()));
    assert_eq!(ack(json!({ "projectKey": "TST" })).status, 400);

    // The maintainer is called when nobody is named; a notebook of another machine takes no note.
    client.post(&format!("{TICKETS}/TST-T002/comments"), json!({ "text": "and @ann" }));
    let all = client.get("/api/mentions").data();
    assert_eq!((&all["agent"], column(&all["mentions"], "id")), (&json!("ann"), vec!["TST-T002".to_string(), "AWY-T001".into()]));
    let chosen = client.get("/api/mentions?project=AWY").data();
    assert_eq!((column(&chosen["mentions"], "id"), chosen["projects"].as_array().unwrap().len()), (vec!["AWY-T001".to_string()], 2));
    assert_eq!(client.post("/api/mentions/ack-all", json!({ "project": "AWY" })).data(), json!({ "agent": "ann", "acked": 0, "skipped": 1 }));
    assert_eq!(client.post("/api/mentions/ack-all", json!({})).data(), json!({ "agent": "ann", "acked": 1, "skipped": 1 }));
}

#[test]
fn stores_that_were_not_read_yet_are_said_to_be_so_and_not_shown_as_empty() {
    let store = Store::new("unread");
    let served = store.serve_unfilled();
    let asked = |path: &str| served.client.get(path);
    // As a first read that is under way leaves it: the tables stand, and none of the stores is in them.
    store.fill();
    let unread = |is_unread: bool| {
        let sql = if is_unread { "UPDATE meta SET key = 'kept' WHERE key = 'hydrated_at'" } else { "UPDATE meta SET key = 'hydrated_at' WHERE key = 'kept'" };
        assert_eq!(rusqlite::Connection::open(store.path("cache/workflow.db")).unwrap().execute(sql, []).unwrap(), 1);
    };
    unread(true);
    for path in ["/api/projects", "/api/waiting", "/api/mentions", TICKETS] {
        let answer = asked(path);
        assert_eq!(answer.refused(), (503, "warming".into()), "{path}");
        assert!(answer.head.contains("retry-after"));
    }
    assert_eq!((asked("/health").data()["cacheFresh"].clone(), asked("/api/questions/counts").status), (json!(false), 200));
    unread(false);
    assert_eq!((asked("/api/projects").status, asked("/health").data()["cacheFresh"].clone()), (200, json!(true)));
}

#[test]
fn a_comment_whose_line_ends_in_two_characters_is_one_too() {
    let store = Store::new("ends");
    let file = "repos/fixture-proj/.ai/tickets/TST-T001-seed.md";
    let text = store.read(file) + "- [2026-07-24 09:00] (comment) @claude: one for @ann\r\n- [2026-07-24 09:01] (comment) @claude: two for @ann\n";
    store.write(file, &text);
    let served = store.serve();
    let refs = column(&served.client.get("/api/mentions?project=TST").data()["mentions"], "ref");
    assert_eq!(refs, ["TST-T001#2", "TST-T001#1"]);
    assert_eq!(served.client.post("/api/mentions/ack", json!({ "projectKey": "TST", "ref": refs[0] })).data()["already"], false);
    let after = served.client.get("/api/mentions?project=TST").data();
    assert_eq!((&after["mentions"][0]["ref"], &after["mentions"][0]["excerpt"], &after["unreadCount"]), (&json!("TST-T001#1"), &json!("one for @ann"), &json!(1)));
}

#[test]
fn a_move_keeps_every_refusal_of_the_command() {
    let store = Store::new("moves");
    let served = store.serve();
    let client = &served.client;
    let go = |id: &str, body: Value| client.post(&format!("{TICKETS}/{id}/status"), body);
    let before = store.ticket("TST-T001");
    assert_eq!(go("TST-T001", json!({ "status": "done", "comment": "shipped" })).refused(), (403, "human_only".into()));
    assert_eq!(go("TST-T002", json!({ "status": "review" })).refused(), (422, "evidence_floor".into()));
    assert_eq!(go("TST-T001", json!({ "status": "todo" })).refused(), (422, "send_back_needs_comment".into()));
    assert_eq!(go("TST-T001", json!({ "status": "nowhere" })).refused(), (400, "write_failed".into()));
    assert_eq!(go("TST-T001", json!({})).refused(), (400, "bad_request".into()));
    assert_eq!(go("TST-T999", json!({ "status": "review" })).refused(), (404, "not_found".into()));
    let landed = go("TST-T005", json!({ "status": "todo", "comment": "again" }));
    assert!(landed.status == 400 && landed.text.contains("landed commit"));
    assert_eq!(store.ticket("TST-T001"), before);

    assert_eq!(go("TST-T003", json!({ "status": "review" })).data(), json!({ "id": "TST-T003", "from": "doing", "to": "review", "archived": false, "warnings": [] }));
    assert_eq!(client.get("/api/projects").data()[0]["reviewCount"], 2);
    assert_eq!(go("TST-T003", json!({ "status": "doing", "agent": "ann", "comment": { "text": " needs fix X " } })).status, 200);
    let text = store.ticket("TST-T003");
    let (said, moved) = (text.find("@ann: @claude needs fix X\n").unwrap(), text.rfind("(status) review → doing").unwrap());
    assert!(said < moved && text.contains("(comment) status set via web API (agent: ann)"));
    assert_eq!(client.get("/api/mentions?agent=claude").data()["mentions"][0]["id"], "TST-T003");
}

#[test]
fn criteria_and_tickets_are_made_and_ticked() {
    let store = Store::new("criteria");
    let served = store.serve();
    let client = &served.client;
    let act = |what: &str| client.post(&format!("{TICKETS}/TST-T002/criteria{what}"), json!({}));
    assert_eq!(act("/0/tick").data(), json!({ "id": "TST-T002", "index": 0, "checked": true, "criterion": "only criterion" }));
    assert_eq!(act("/0/tick").refused(), (409, "stale_criterion".into()));
    assert_eq!(act("/0/untick").data()["checked"], false);
    assert_eq!((act("/9/tick").status, act("/-1/tick").refused()), (400, (400, "bad_request".into())));
    assert_eq!(client.post(&format!("{TICKETS}/TST-T999/criteria/0/tick"), json!({})).status, 404);
    assert_eq!(client.post(&format!("{TICKETS}/TST-T002/criteria"), json!({ "text": " added " })).status, 201);
    for text in [json!("  "), json!("one\ntwo"), json!(null)] {
        assert_eq!(client.post(&format!("{TICKETS}/TST-T002/criteria"), json!({ "text": text })).status, 400);
    }
    let shown = json!([{ "index": 0, "text": "only criterion", "checked": false }, { "index": 1, "text": "added", "checked": false }]);
    assert_eq!(ticket(client, "TST-T002")["acceptanceCriteria"], shown);

    let made = client.post(TICKETS, json!({ "type": "feature", "title": "Made from the page", "priority": "high", "description": "why it matters" })).data();
    assert_eq!(made, json!({ "id": "TST-T008", "file": ".ai/tickets/TST-T008-made-from-the-page.md" }));
    let new = ticket(client, "TST-T008");
    assert_eq!((&new["status"], &new["priority"], &new["description"]), (&json!("todo"), &json!("high"), &json!("why it matters")));
    for body in [json!({ "title": "x" }), json!({ "type": "feature", "title": " " }), json!({ "type": "wat", "title": "x" }), json!({ "type": "feature", "title": "x", "priority": "urgent" })] {
        assert_eq!(client.post(TICKETS, body.clone()).status, 400, "{body}");
    }
    for (path, body) in [("tickets", json!({ "type": "feature", "title": "x" })), ("tickets/AWY-T001/criteria", json!({ "text": "x" })), ("tickets/AWY-T001/criteria/0/tick", json!({}))] {
        assert_eq!(client.post(&format!("/api/projects/AWY/{path}"), body).refused(), (409, "not_writable".into()), "{path}");
    }
}

#[test]
fn a_project_is_renamed_as_it_was_typed() {
    let store = Store::new("rename");
    let served = store.serve();
    let rename = |name: Value| served.client.send("PATCH", "/api/projects/TST", &json!({ "displayName": name }));
    for name in ["Test Project", "A \"Quoted\" \\ Name"] {
        assert_eq!(rename(json!(name)).data(), json!({ "key": "TST", "displayName": name }));
        assert_eq!(served.client.get("/api/projects").data()[0]["displayName"], name);
    }
    let config = store.read("repos/fixture-proj/.ai/config.yml");
    assert!(config.ends_with("display_name: \"A \\\"Quoted\\\" \\\\ Name\"\n") && config.matches("display_name").count() == 1);
    for name in [json!("  "), json!("two\nlines"), json!("x".repeat(49)), json!(null)] {
        assert_eq!(rename(name).refused(), (400, "bad_request".into()));
    }
}

#[test]
fn what_waits_on_the_maintainer_is_one_board() {
    let store = Store::new("waiting");
    let served = store.serve();
    let board = served.client.get("/api/waiting").data();
    assert_eq!(column(&board, "project"), ["away-notes", "fixture-proj"]);
    assert_eq!(column(&board[1]["items"], "kind"), ["review", "question", "needs", "needs"]);
    assert_eq!(board[1]["items"][2]["text"], "look at the page and its colours");
    assert_eq!(board[0]["items"][0], json!({ "kind": "review", "id": "AWY-T001", "title": "waiting item", "updated": "", "text": "AWY-T001 in review — awaiting your `done`" }));
}

#[test]
fn questions_are_cut_into_pages_filtered_and_marked_seen() {
    let store = Store::new("questions");
    let served = store.serve();
    let client = &served.client;
    let ask = |query: &str| client.get(&format!("/api/questions?{query}")).data();
    let first = ask("status=all");
    assert_eq!((&first["total"], &first["pages"], &first["records"].as_array().unwrap().len()), (&json!(64), &json!(3), &25));
    assert_eq!(first["records"][0]["words"], "Why does <script>x()</script> run?");
    let last = ask("status=all&page=99&pageSize=50");
    assert_eq!((&last["page"], last["records"].as_array().unwrap().len()), (&json!(2), 14));
    assert_eq!((ask("pageSize=7")["pageSize"].clone(), ask("page=x")["page"].clone()), (json!(25), json!(1)));
    assert_eq!(column(&ask("status=unseen")["records"], "id"), ["qa-new", "qa-seen"]);
    assert_eq!(column(&ask("status=answered&project=fixture-proj")["records"], "id"), ["qa-seen"]);
    assert_eq!(column(&ask("q=%20BEHIND%20the+bend")["records"], "id"), ["qa-new"]);
    assert_eq!(column(&ask("status=dismissed")["records"], "id"), ["qa-gone"]);
    assert_eq!(column(&first["projects"], "label"), ["Beta Works", "Fixture Proj", "Gamma Lab"]);
    assert_eq!(client.get("/api/questions?status=nonsense").status, 400);

    let log = store.read("home/claude-kit-asked/events.jsonl");
    let seen = |at: &str| client.post("/api/questions/seen", json!({ "upTo": at }));
    assert_eq!((seen("garbage").status, seen("2999-01-01T00:00:00.000Z").status), (400, 400));
    assert_eq!(store.read("home/claude-kit-asked/events.jsonl"), log);
    assert_eq!(seen("2026-12-08T03:20:00.000Z").data()["unseen"], 1);
    assert_eq!(client.get("/api/questions/counts").data()["unseen"], 1);
}

#[test]
fn the_stream_says_the_counts_at_once_and_when_they_change() {
    let store = Store::new("stream");
    let served = store.serve();
    let mut lines = BufReader::new(served.client.open("/api/questions/stream")).lines().map(Result::unwrap).filter_map(|line| line.strip_prefix("data: ").map(|data| serde_json::from_str::<Value>(data).unwrap()));
    assert_eq!(lines.next().unwrap()["total"], 64);
    served.client.post("/api/questions/seen", json!({ "upTo": "2026-12-08T03:20:00.000Z" }));
    assert_eq!(lines.next().unwrap()["unseen"], 1);
    served.web.leave();
    assert!(lines.next().is_none());
}
