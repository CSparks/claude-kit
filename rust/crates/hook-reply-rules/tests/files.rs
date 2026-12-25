//! The readers of transcripts, config, project folders and the state files, compared with the JavaScript over one
//! fixture folder. Both sides write the state files and both read what the two wrote.

mod common;

use common::Temp;
use hook_reply_rules::asked_notice::{self as notice, AskedRecord};
use hook_reply_rules::gate_strictness::{self as strictness, Block};
use hook_reply_rules::project_name::{self, Project};
use hook_reply_rules::stop_rules_config::{self as config, ClosingLimits, NO_LIMIT};
use hook_reply_rules::{announced_landings, asked_detect, asked_scan, closing_reply, latest_message, open_work};
use hook_reply_rules::{question_audits, quiet_advice, turn_transcript};
use kit_base::{Clock, Env};
use kit_store::registry::Registry;
use serde_json::{json, Value};

/// 2026-12-24T12:00:00Z.
const NOW: i64 = 1_798_113_600_000;

fn user(text: &str, at: &str) -> Value {
    json!({ "type": "user", "timestamp": at, "message": { "role": "user", "content": text } })
}

fn said(text: &str) -> Value {
    json!({ "type": "assistant", "message": { "role": "assistant", "content": [{ "type": "text", "text": text }] } })
}

fn transcripts(temp: &Temp) -> Vec<&'static str> {
    let at = "2026-12-24T11:59:00.250Z";
    let result = json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "content": "ok" }] } });
    let queued = json!({ "type": "attachment", "timestamp": at, "attachment": { "type": "queued_command", "prompt": "and why is it slow?", "origin": { "kind": "human" } } });
    let turn = json!({ "type": "system", "subtype": "turn_duration" });
    let lists: [(&str, Vec<Value>); 4] = [
        ("plain.jsonl", vec![
            user("Why is the road broken? Push it.", "2026-12-24T11:00:00Z"),
            said("Landed 1a2b3c4d and ABCDEF0123."),
            user("<system-reminder>not typed</system-reminder>", at),
            said("Done: deadbeef1 is pushed."),
            result.clone(),
            said(""),
        ]),
        ("queued.jsonl", vec![user("first", at), said("one 7777777 two"), turn.clone(), queued, result, said("x")]),
        ("answered.jsonl", vec![
            json!({ "type": "user", "isMeta": true, "message": { "content": "meta" } }),
            user("I don't know why the door sticks", "2026-12-24T11:30:00+01:00"),
            user("Stop hook feedback: not his", at),
            json!({ "type": "user", "origin": { "kind": "task-notification" }, "message": { "content": "Where did it go?" } }),
            turn,
        ]),
        ("empty.jsonl", vec![]),
    ];
    let mut names = Vec::new();
    for (name, entries) in lists {
        let text: String = entries.iter().map(|e| format!("{e}\n")).collect();
        temp.write(name, &format!("{text}not json\n"));
        names.push(name);
    }
    names.push("missing.jsonl");
    names
}

fn project(temp: &Temp) {
    temp.write(
        "project/.ai/config.yml",
        "display_name: \"The Road Game\"  # shown\r\nclosing_reply_max_words: 90\r\nclosing_reply_max_lines: 0\r\nclosing_reply_max_bullets: '7'\r\nquiet_hours: 22:30-07:00 # nights\r\nloop_rulings: [\"KIT-D001\", KIT-D002, KIT-D003, ]\r\n",
    );
    temp.write("project/.ai/decisions/KIT-D001-loop.md", "---\nid: KIT-D001\ntitle: keep going\n---\nbody\n");
    temp.write("project/.ai/decisions/KIT-D002-old.md", "---\nid: KIT-D002\n---\nbody\n");
    temp.write("project/.ai/decisions/KIT-D004-new.md", "---\nid: KIT-D004\nsupersedes: KIT-D002\n---\nbody\n");
    temp.write("project/inner/src/.keep", "");
    temp.write("jollys-vinyl/README.md", "# Jolly's Vinyl - a shop\n");
    temp.write("a/stiletto-2349/.keep", "");
    temp.write("b/stiletto-2349/.keep", "");
    temp.write("tools/llm_gpu/README.md", "# Something else\n");
}

fn registry(temp: &Temp) -> Registry {
    let mut registry = Registry::default();
    registry.projects.insert("OUT".into(), temp.path("project").into());
    registry.projects.insert("IN".into(), temp.path("project/inner").into());
    registry
}

fn records() -> Vec<Value> {
    let long = "why is the frontage census wrong on every one of the sloped roads of the new town? ".repeat(3);
    (1..=4)
        .map(|n| json!({ "id": format!("q{n}"), "words": long, "project": "Road Game", "answers": [{ "text": "old" }, { "text": format!("answer {n}\n  {long}") }] }))
        .collect()
}

fn read_records(records: &[Value]) -> Vec<AskedRecord<'_>> {
    records
        .iter()
        .map(|r| AskedRecord {
            id: r["id"].as_str().unwrap_or(""),
            words: r["words"].as_str().unwrap_or(""),
            project: r["project"].as_str().unwrap_or(""),
            answer: r["answers"][1]["text"].as_str().unwrap_or(""),
        })
        .collect()
}

fn notices(records: &[Value]) -> Vec<String> {
    let list = read_records(records);
    vec![
        notice::recorded_notice(&list),
        notice::answers_line(&list, "http://page"),
        notice::answers_notice(&list[..1], "http://page"),
        notice::address_notice("http://page"),
        notice::pending_notice(&list),
        notice::answer_command(list[0].id),
        notice::dismiss_command(list[0].id),
    ]
}

fn state_records(env: &Env) {
    question_audits::record_audit(env, NOW, "rust", "p", Some("call-rust"), &["cost".into(), "effect".into()]);
    question_audits::record_audit(env, NOW, "rust", "p", Some("call-rust-2"), &[]);
    question_audits::record_audit(env, NOW, "rust", "p", None, &["cost".into()]);
    strictness::record_block(env, &Block { session: "rust", check: "alpha", project: "p", line: "a\n\tline", ..Block::default() }, NOW);
    strictness::record_block(env, &Block { check: "alpha", ..Block::default() }, NOW);
    strictness::record_verdict(env, "alpha", false, "", "rust", NOW);
    strictness::record_verdict(env, "beta", true, &"long note ".repeat(40), "rust", NOW);
}

fn ours(temp: &Temp, env: &Env, spec: &Value, clock: Clock) -> Value {
    let root = temp.path("project");
    let files: Vec<String> = spec["transcripts"].as_array().unwrap().iter().map(|t| temp.path(t.as_str().unwrap())).collect();
    let entries = |file: &str| -> Vec<Value> {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    };
    let limits = config::closing_limits(&root);
    let asked = ClosingLimits { words: NO_LIMIT, lines: NO_LIMIT, ..limits };
    let hours = config::quiet_hours(&root);
    let quiet: Vec<Option<String>> = spec["instants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|at| {
            let mut env = env.clone();
            env.set("CLAUDE_KIT_NOW", at.as_str().unwrap());
            quiet_advice::quiet_now(&root, &env, clock).map(|hours| quiet_advice::quiet_line(&hours))
        })
        .collect();
    let strings = |key: &str| spec[key].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect::<Vec<_>>();
    let held: Vec<(Value, String, String)> = spec["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let root = p["root"].as_str().filter(|r| !r.is_empty()).map(|r| temp.path(r)).unwrap_or_default();
            (p.clone(), root, temp.path(p["ai"].as_str().unwrap()))
        })
        .collect();
    let projects: Vec<Project> = held
        .iter()
        .map(|(p, root, ai)| Project { key: p["key"].as_str().unwrap(), name: p["name"].as_str().unwrap(), root, ai_dir: ai })
        .collect();
    let mut audited: Vec<String> = question_audits::audited_calls(env).into_iter().collect();
    audited.sort();
    let events = strictness::read_events(env);
    let filings = [json!({ "gate": "alpha" }), json!({ "gate": "gamma" })];
    json!({
        "turns": files.iter().map(|f| { let t = turn_transcript::parse_transcript(f); json!({ "start": t.turn_start_ms, "last": t.last_assistant }) }).collect::<Vec<_>>(),
        "latest": files.iter().map(|f| latest_message::latest_message(f).map(|m| json!({ "text": m.text, "answered": m.answered }))).collect::<Vec<_>>(),
        "shas": files.iter().map(|f| { let text = std::fs::read_to_string(f).unwrap_or_default(); announced_landings::shas_named_before(&text.split('\n').filter(|l| !l.is_empty()).collect::<Vec<_>>()) }).collect::<Vec<_>>(),
        "human": files.iter().map(|f| asked_scan::human_messages(&entries(f)).into_iter().map(|m| json!({ "text": m.text, "at": m.at, "asked": asked_detect::questions_in(&m.text) })).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "limits": [limits.words, limits.lines, limits.bullets, limits.bullet_words],
        "hours": hours.map(|h| json!({ "start": h.start, "end": h.end, "label": h.label, "emergency": h.emergency })),
        "rulings": config::loop_rulings(&root),
        "loops": open_work::open_loops(&root),
        "quiet": quiet,
        "hint": closing_reply::shape_hint(&limits),
        "nudge": closing_reply::concision_nudge(&["9 lines, over the soft ceiling of 8".into()], &limits),
        "nudgeAsked": closing_reply::concision_nudge(&["x".into()], &asked),
        "readable": strings("folders").iter().map(|f| project_name::readable_name(f)).collect::<Vec<_>>(),
        "meaningful": strings("paths").iter().map(|p| project_name::meaningful_folder(&temp.path(p))).collect::<Vec<_>>(),
        "filed": strings("paths").iter().map(|p| project_name::project_name_for(&temp.path(p), &registry(temp))).collect::<Vec<_>>(),
        "proper": project_name::proper_names(&projects),
        "notices": notices(spec["records"].as_array().unwrap()),
        "audited": audited,
        "misses": question_audits::misses_since(env, "p", 7, NOW).into_iter().map(|m| json!({ "session": m.session, "count": m.count })).collect::<Vec<_>>(),
        "report": strictness::report_lines(&strictness::strictness_report(&events, &filings, 1)),
        "events": events,
    })
}

#[test]
fn files_read_and_written_match_the_javascript() {
    let temp = Temp::new();
    project(&temp);
    let spec = json!({
        "now": NOW,
        "transcripts": transcripts(&temp),
        "instants": ["2026-12-24T23:30", "2026-12-24T12:00", "2026-12-24T06:59:00", "1798113600000", "2026-12-24T21:45:00Z", "2026-12-24"],
        "folders": ["road-generator", "stiletto-2349", "llm_gpu", "a  b--c"],
        "paths": ["project/inner/src", "project/.ai", "project", "tools/llm_gpu", "a/stiletto-2349"],
        "projects": [
            { "key": "RG", "name": "rg", "root": "project", "ai": "project/.ai" },
            { "key": "JV", "name": "jv", "root": "jollys-vinyl", "ai": "none" },
            { "key": "SA", "name": "s", "root": "a/stiletto-2349", "ai": "none" },
            { "key": "SB", "name": "s", "root": "b/stiletto-2349", "ai": "none" },
            { "key": "NR", "name": "no-root", "root": "", "ai": "none" },
        ],
        "records": records(),
    });
    temp.write("spec.json", &spec.to_string());
    let state = temp.path("state");
    std::fs::create_dir_all(&state).unwrap();
    let env = Env::from_pairs([("CLAUDE_KIT_REAP_STAMP_DIR", state.as_str())]);
    state_records(&env);
    let theirs = common::oracle("files.mjs", &[&temp.0], &[("CLAUDE_KIT_REAP_STAMP_DIR", &state), ("CLAUDE_KIT_NOW", "")]);
    let clock = Clock { now_ms: NOW, ..Clock::system() };
    let mine = ours(&temp, &env, &spec, clock);
    common::same(&mine, &theirs);
    assert!(theirs["turns"][0]["start"].as_i64().unwrap() > 0);
    assert!(theirs["audited"].as_array().unwrap().len() == 3 && theirs["report"].as_array().unwrap().len() > 3);
}

#[test]
fn a_scan_records_each_question_once_and_reads_only_new_bytes() {
    let temp = Temp::new();
    let line = |text: &str, at: &str| format!("{}\n", user(text, at));
    let old = line("Why was this never asked?", "2026-12-24T10:00:00Z");
    let new = line("How does the gate work? Push it.", "2026-12-24T11:59:00Z");
    let file = temp.write("t.jsonl", &format!("{old}{new}{{\"half"));
    let scan = asked_scan::Scan { dir: &temp.0, file: &file, session: "s/1", project: "Road Game" };
    let mut add = |q: &asked_scan::NewQuestion| Ok(Some(format!("{}|{}|{}", q.words, q.at.as_deref().unwrap_or(""), q.source)));
    let offset = temp.path("scan-state/s_1.json");

    // A record that fails leaves the offset, so the message is read again.
    let mut full = |_: &asked_scan::NewQuestion| Err::<Option<String>, _>(std::io::Error::other("disk full"));
    let failed = asked_scan::scan_transcript(&scan, NOW, &mut full);
    assert!(failed.made.is_empty() && failed.error.is_some());
    assert!(std::fs::metadata(&offset).is_err());

    let made = asked_scan::scan_transcript(&scan, NOW, &mut add);
    assert_eq!(made.made, ["How does the gate work?|2026-12-24T11:59:00.000Z|transcript"]);
    assert_eq!(std::fs::read_to_string(&offset).unwrap(), format!("{{\"offset\":{}}}", old.len() + new.len()));

    // Nothing new: the offset file is not written again.
    let written = |path: &str| std::fs::metadata(path).unwrap().modified().unwrap();
    let before = written(&offset);
    std::thread::sleep(std::time::Duration::from_millis(30));
    assert!(asked_scan::scan_transcript(&scan, NOW, &mut add).made.is_empty());
    assert_eq!(written(&offset), before);

    // Written anew and longer: the offset no longer lies after a line, so the messages before it are read.
    temp.write("t.jsonl", &(line("Is it done?", "2026-12-24T11:59:30Z") + &line(&"long ".repeat(200), "2026-12-24T11:59:40Z")));
    assert_eq!(asked_scan::scan_transcript(&scan, NOW, &mut add).made, ["Is it done?|2026-12-24T11:59:30.000Z|transcript"]);

    let unseen = asked_scan::Scan { session: "s2", ..scan };
    assert!(asked_scan::scan_or_skip(&unseen, NOW, &mut add).made.is_empty());
    let size = std::fs::metadata(&file).unwrap().len();
    assert_eq!(std::fs::read_to_string(temp.path("scan-state/s2.json")).unwrap(), format!("{{\"offset\":{size}}}"));
}
