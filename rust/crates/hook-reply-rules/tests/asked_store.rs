//! The question store: each side reads what the other wrote.

mod common;

use common::Temp;
use hook_reply_rules::asked_scan::NewQuestion;
use hook_reply_rules::asked_store::{self as store, Record};
use serde_json::{json, Value};

const NOW: i64 = 1_796_716_800_000; // 2026-12-08T08:00:00Z

fn ask(dir: &str, project: &str, session: &str, words: &str, at: &str) -> Option<Record> {
    let question = NewQuestion { project, session, words, message: words, at: Some(at.to_string()), source: "prompt" };
    store::add_question(dir, &question, NOW).expect("the store is written")
}

fn record(r: &Record) -> Value {
    let mut value = json!({
        "id": r.id, "asked": r.asked, "project": r.project, "session": r.session, "key": r.key, "words": r.words,
        "message": r.message, "source": r.source, "toldAt": r.told_at,
        "answers": r.answers.iter().map(|a| json!({ "at": a.at, "by": a.by, "text": a.text })).collect::<Vec<_>>(),
        "dismissed": Value::Null,
    });
    if let Some(d) = &r.dismissed {
        value["dismissed"] = json!({ "at": d.at, "reason": d.reason });
    }
    value
}

fn read(dir: &str) -> Value {
    let state = store::read_state(dir);
    let c = store::counts_of(&state);
    let ids = |records: Vec<Record>| records.into_iter().map(|r| r.id).collect::<Vec<_>>();
    json!({
        "state": { "records": state.records.iter().map(record).collect::<Vec<_>>(), "seenUpTo": state.seen_up_to },
        "counts": { "open": c.open, "answered": c.answered, "dismissed": c.dismissed, "total": c.total, "unseen": c.unseen, "seenUpTo": c.seen_up_to },
        "summary": store::summary_line(dir, None),
        "unannounced": ids(store::unannounced(dir, "s1", "p", NOW)),
        "open": ids(store::open_for(dir, "s3")),
    })
}

#[test]
fn each_side_reads_what_the_other_wrote() {
    let temp = Temp::new();
    let (mine, theirs) = (temp.path("mine"), temp.path("theirs"));
    let a = ask(&mine, "road-generator", "s1", "How big is it?", "2026-12-08T03:45:59.383Z").unwrap();
    assert!(ask(&mine, "road-generator", "s1", "  HOW big is it?  ", "2026-12-08T03:50:00.000Z").is_none());
    let b = ask(&mine, "groovegrid", "s2", "Why is the kit slow?", "2026-12-08T04:00:00.000Z").unwrap();
    let c = ask(&mine, "p", "s3", "Where is it?", "2026-12-08T07:40:00.000Z").unwrap();
    let d = ask(&mine, "p", "nosession", "Who wrote it?", "2026-12-08T07:41:00.000Z").unwrap();
    store::answer_question(&mine, &a.id, "  About 12 GB.  ", "s1", "2026-12-08T05:00:00.000Z").unwrap();
    store::answer_question(&mine, &d.id, "Claude.", "cli", "2026-12-08T06:00:00.000Z").unwrap();
    store::dismiss_question(&mine, &b.id, "", "cli", "2026-12-08T07:00:00.000Z").unwrap();
    store::set_project(&mine, &c.id, " p ", "2026-12-08T07:01:00.000Z").unwrap();
    store::mark_seen(&mine, "2026-12-08T05:30:00.000Z").unwrap();
    assert_eq!(store::unannounced(&mine, "s1", "p", NOW).len(), 2);
    store::mark_told(&mine, &[&a.id], "s1", "2026-12-08T07:30:00.000Z").unwrap();

    let ours = read(&mine);
    let long = "x".repeat(2000);
    let errors = [(a.id.as_str(), "  "), (a.id.as_str(), long.as_str()), ("qa-nope", "x"), ("qa-", "x")]
        .map(|(id, text)| store::answer_question(&mine, id, text, "cli", "2026-12-08T07:50:00.000Z").unwrap_err());
    let js = common::oracle("asked-store.mjs", &[&mine, &theirs], &[]);
    let mut expected = ours.clone();
    expected["errors"] = json!(errors);
    expected["written"] = read(&theirs);
    common::same(&expected, &js);
    assert!(store::read_config(&theirs));
    assert!(ask(&theirs, "p", "s1", "why is it slow?", "2026-12-08T07:10:00.000Z").is_none(), "one key on both sides");
    store::write_config(&theirs, false).unwrap();
    assert!(!store::read_config(&theirs));
}

#[test]
fn the_registry_is_read_again_only_when_its_file_changed() {
    let temp = Temp::new();
    let file = temp.write("registry.json", r#"{"projects":{"a":{}}}"#);
    let env = kit_base::Env::from_pairs([("CLAUDE_KIT_REGISTRY", file.as_str())]);
    let first = hook_reply_rules::project_name::cached_registry(&env);
    assert!(std::sync::Arc::ptr_eq(&first, &hook_reply_rules::project_name::cached_registry(&env)));
    temp.write("registry.json", r#"{"projects":{"a":{},"b":{}}}"#);
    assert_eq!(hook_reply_rules::project_name::cached_registry(&env).projects.len(), 2);
}
