//! The modules of this folder against the JavaScript originals on the same inputs (parity.mjs, one node process per test),
//! and their file behaviour on fixture folders.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use kit_base::Env;
use serde_json::{json, Value};

use super::*;
use crate::turn_state::TurnStore;

const NOW: i64 = 1_798_133_971_000;
const HOUR: i64 = 3_600_000;
const WEIGHT_SCALE: f64 = 1_000_000_000.0;

fn fixture(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kit-questions-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("a fixture folder");
    dir
}

fn path(dir: &std::path::Path) -> String {
    dir.to_string_lossy().into_owned()
}

fn javascript(cases: &[Value], env: &[(&str, &str)]) -> Vec<Value> {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/src/questions/parity.mjs");
    let mut child = Command::new("node")
        .arg(script)
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("node starts");
    child.stdin.take().expect("a pipe").write_all(json!(cases).to_string().as_bytes()).expect("node reads");
    let output = child.wait_with_output().expect("node ends");
    assert!(output.status.success(), "parity.mjs failed");
    serde_json::from_slice(&output.stdout).expect("node prints JSON")
}

fn agree(pairs: &[(Value, Value)], env: &[(&str, &str)]) {
    let cases: Vec<Value> = pairs.iter().map(|(case, _)| case.clone()).collect();
    for ((case, ours), theirs) in pairs.iter().zip(javascript(&cases, env)) {
        assert_eq!(ours, &theirs, "case {case}");
    }
}

fn summaries(out: &mut Vec<(Value, Value)>) {
    out.push((json!(["briefRule", []]), json!(question_brief::brief_rule())));
    let long = "word ".repeat(question_brief::BRIEF_MIN_WORDS);
    for (prose, narration) in [("too short\u{a0}here", false), (long.as_str(), false), (long.as_str(), true), ("", false)] {
        let ours: Vec<Value> =
            question_brief::brief_problems(prose, narration).into_iter().map(|p| json!({ "part": p.part, "wanted": p.wanted })).collect();
        out.push((json!(["brief", [prose, narration]]), json!(ours)));
    }
    let long_report = format!("The gate refused {}.", "a very long call é ".repeat(20));
    for text in [
        "Pick the colour. The call was refused twice.\nA KIT BUG! Commit 5953e05f makes Shift add. Landed as 5953e05f? Cost is low.",
        "I filed a kit bug. Blocked? The hook blocked it.\n\n\nBefore it reached you.  My own process slip.",
        "nothing to report here",
        "It was\trefused. The gate\u{a0}blocked it. A mistake  \u{a0}of mine. Pushed abc1234é.",
        long_report.as_str(),
    ] {
        let ours = json!([question_summary_only::off_topic_lines(text), question_summary_only::summary_only_problem(text)]);
        out.push((json!(["offTopic", [text]]), ours));
    }
    // The cases of question-summary-only.test.mjs: a report is found, a decision about gates or a blocked road passes.
    let reports = [
        "The questionnaire was refused once before it reached you: a process slip of mine, now done.",
        "PROCESS FAILURE: the question gate blocked my first attempt.",
        "A hook blocked the call, so this is the resend.",
        "Gate too strict, recorded with gate-strictness.",
        "I filed it as a kit bug and dispatched the kit agent.",
        "Landed in commit 3e4d3f96 and pushed; runtime 93b2042b is published.",
    ];
    let about_gates = [
        "Decide whether the question gate refuses a summary that reports a block, or only warns about it.",
        "Option A blocks the call when a hook finds a refusal report in the summary; Option B prints a warning and lets it through.",
        "The road is blocked at the harbour gate by the new crane, so the bus route needs a detour.",
    ];
    for (text, expected) in reports.iter().map(|t| (*t, 1)).chain(about_gates.iter().map(|t| (*t, 0))) {
        assert_eq!(question_summary_only::off_topic_lines(text).len(), expected, "{text}");
        let ours = json!([question_summary_only::off_topic_lines(text), question_summary_only::summary_only_problem(text)]);
        out.push((json!(["offTopic", [text]]), ours));
    }
    let lines = vec!["one".to_string(), "two".to_string()];
    out.push((json!(["audit", [lines, "filed"]]), json!(question_summary_only::summary_only_audit_message(&lines, "filed"))));
    for context in ["", "now"] {
        let ours = json!([
            bill_of_work::bill_of_work_lines(),
            bill_of_work::open_notice(&lines, context),
            bill_of_work::kit_ticket_notice(&lines, context)
        ]);
        out.push((json!(["bill", [lines, context]]), ours));
    }
    let questions = json!([{ "question": " Which  Colour?", "options": [{ "label": "Red (Recommended)" }, {}] }, { "question": null }]);
    for summary in ["  The sky is blue today and the grass is very green indeed yes", "", "short one"] {
        let blocks = json!([{ "kind": "tool", "text": summary }, { "kind": "text", "text": "Note: the sky is  blue today and the grass is very green. short one" }]);
        let ours = json!([
            summary_drafts::questions_key(&questions),
            summary_drafts::summary_shown_as_text(summary, blocks.as_array().expect("an array")),
            summary_drafts::shown_note(summary)
        ]);
        out.push((json!(["drafts", [questions, summary, blocks]]), ours));
    }
}

fn matching(out: &mut Vec<(Value, Value)>) {
    let sets: Vec<Vec<String>> = [vec!["alpha", "beta"], vec!["alpha"], vec!["gamma"], vec!["alpha"]]
        .iter()
        .map(|set| set.iter().map(|s| s.to_string()).collect())
        .collect();
    let rarity = stem_rarity::StemRarity::new(&sets, 0.15, 2);
    let stems = ["alpha", "beta", "gamma", "none"];
    // Weights are compared as fixed-point: the two languages' logarithms may differ in the last digit.
    let ours: Vec<Value> = stems.iter().map(|s| json!([(rarity.weight(s) * WEIGHT_SCALE).round() as i64, rarity.is_rare(s)])).collect();
    out.push((json!(["rarity", [sets, 0.15, 2, stems, WEIGHT_SCALE]]), json!(ours)));
    out.push((json!(["generic", []]), json!(generic_stems::GENERIC_STEMS)));
    for text in ["Settings setting times ponies Building the roads", "Pocket interiors, hallways and ceilings; ran lines", ""] {
        let list = |s: question_grounding::Stems| s.iter().cloned().collect::<Vec<String>>();
        let ours = json!([list(question_grounding::option_stems(text)), list(question_grounding::folded_stems(text))]);
        out.push((json!(["stems", [text]]), ours));
    }
    let doc = |id: &str, title: &str, text: &str| question_grounding::Doc { id: id.into(), kind: "decision".into(), title: title.into(), text: text.into() };
    let docs = vec![
        doc("KIT-D9", "Pocket interior lighting", "lamps in pockets"),
        doc("KIT-D10", "Pocket interior lighting", "lamps"),
        doc("KIT-T10", "Pocket interior lighting", "lamps"),
        doc("ab-D1", "Pocket interior lighting", "lamps"),
        doc("KIT-D3", "Harbour crane animation", "cables swing"),
        doc("KIT-D4", "Failing suite", "pockets interior"),
    ];
    let questions = json!([{ "options": [{ "label": "Pocket interior lighting (Recommended)" }, { "label": "Animate harbour cranes" }] }]);
    for cited in ["", "see KIT-D9 and KIT-T10"] {
        let ours: Vec<Value> = question_grounding::grounding_misses(&docs, &questions, cited)
            .into_iter()
            .map(|m| json!({ "option": m.option, "id": m.id, "kind": m.kind, "title": m.title, "words": m.words }))
            .collect();
        let sent: Vec<Value> = docs.iter().map(|d| json!({ "id": d.id, "kind": d.kind, "title": d.title, "text": d.text })).collect();
        out.push((json!(["grounding", [sent, questions, cited]]), json!(ours)));
    }
}

fn records(out: &mut Vec<(Value, Value)>) {
    let open = "---\nid: K-Q001\nstatus: todo\n---\n\n**Q:** Which harbour crane\nanimation speed should ships use?\n\n**Resolution:** <date, answer>\n\n## History\n- [2026-12-01 10:00] (asked) abc  \n- [2026-12-02] (asked) def\n";
    let done = open.replace("<date, answer>", "(2026-12-03) slow").replace("status: todo", "status: resolved").replace('\n', "\r\n");
    for text in [open, done.as_str(), "no frontmatter"] {
        for (asked, id) in [("harbour crane animation speed", "K-Q001"), ("see K-Q001", "K-Q001"), ("unrelated words entirely", "")] {
            let asks: Vec<Value> = question_asks::asked_entries(text).into_iter().map(|a| json!({ "date": a.date, "session": a.session })).collect();
            let ours = json!([
                asks,
                question_asks::resolution_text(text),
                question_asks::question_text(text),
                question_asks::is_open_question(text),
                question_asks::question_matches(asked, text, id)
            ]);
            out.push((json!(["asks", [text, asked, id]]), ours));
        }
    }
    let stamp = crate::tickets::md_body::stamp(NOW);
    out.push((json!(["stampAsk", [open, "sess", stamp]]), json!(question_asks::stamp_ask(open, "sess", NOW))));
    for reply in ["UAT handoff overdue: 30 h of work, blocked by the build.", "Handoff two days late because of X", "UAT is 3d old", "done"] {
        out.push((json!(["opening", [reply]]), json!(uat_day::opening_ok(reply))));
    }
}

fn agents(out: &mut Vec<(Value, Value)>) {
    let dirs = vec!["/r/abc/".to_string(), "D:\\a (1)\\x.y".to_string(), "/".to_string()];
    for (platform, windows) in [("win32", true), ("linux", false)] {
        out.push((json!(["stopPatterns", [dirs, platform]]), json!(runtime_publish_guard::stop_patterns(&dirs, windows))));
    }
    let row = orphan_shells::Orphan { id: "babc123".into(), age_min: 42, command: "  cargo   run \n --release".into(), session: "s".into(), file: "f".into(), ..Default::default() };
    let rows = vec![
        row.clone(),
        orphan_shells::Orphan { pid: Some(7), ppid: Some(1), cmdline: "bash  -c x".into(), ..row.clone() },
        orphan_shells::Orphan { unverified: true, ..row },
    ];
    let sent: Vec<Value> = rows
        .iter()
        .map(|o| json!({ "id": o.id, "ageMin": o.age_min, "command": o.command, "session": o.session, "file": o.file, "pid": o.pid, "ppid": o.ppid, "cmdline": o.cmdline, "unverified": o.unverified }))
        .collect();
    out.push((json!(["orphanLines", [sent]]), json!(orphan_shells::orphan_lines(&rows))));
    let root = "D:\\dev\\a b_é🙂";
    out.push((json!(["slug", [root]]), json!(orphan_shells::project_slug(root))));
    for row in [json!(null), json!({}), json!({ "targetRoot": "d:/A/" }), json!({ "isolation": " Worktree " }), json!({ "targetRoot": "d:/b" })] {
        let ours = json!([dispatch_target::same_tree("D:\\a", "d:/a/"), dispatch_target::row_shares_tree(Some(&row), "d:/a/")]);
        out.push((json!(["tree", ["D:\\a", "d:/a/", row]]), ours));
    }
}

#[test]
fn pure_functions_answer_as_javascript_answers() {
    let mut pairs = Vec::new();
    summaries(&mut pairs);
    matching(&mut pairs);
    records(&mut pairs);
    agents(&mut pairs);
    agree(&pairs, &[]);
}

#[test]
fn a_recorded_handoff_and_a_framework_store_on_a_fixture() {
    let dir = fixture("handoff");
    let root = path(&dir);
    fs::create_dir_all(dir.join(".ai")).expect("a store");
    let turns = TurnStore { dir: path(&dir.join("turns")), uid: None, dry_run: false };
    let records = [
        json!({ "at": "2026-12-20T10:00:00.000Z", "run": "the game", "do": "drive" }),
        json!({ "at": "2026-12-21T10:00:00.000Z", "said": "drove it" }),
    ];
    let mut log = String::new();
    for record in &records {
        log.push_str(&format!("{record}\n"));
        fs::write(uat_day::uat_log(&root), &log).expect("a record");
        uat_day::note_activity(&turns, &root, NOW);
        uat_day::note_activity(&turns, &root, NOW + HOUR);
        let now = NOW + HOUR;
        let status = uat_day::uat_status(&turns, &root, now).expect("a record");
        let ours = json!([
            [status.last, status.work_ms as i64, status.over],
            uat_day::orient_line(&turns, &root, now),
            uat_day::due_line(&turns, &root, now),
            uat_day::stop_check(&turns, &root, "done", false, now, &|| "foot".to_string())
        ]);
        agree(&[(json!(["uat", [root, now]]), ours)], &[("CLAUDE_KIT_TURN_STATE", turns.dir.as_str())]);
    }
    assert!(q_framework::framework_stores(&root, &path(&dir.join("frameworks")), &Env::from_pairs([("CLAUDE_KIT_REGISTRY", path(&dir.join("registry.json")).as_str())])).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_agent_line_shows_the_model_first() {
    let row = |value: Value| value.as_object().cloned().expect("an object");
    let rows = vec![
        row(json!({ "id": "a1", "task": "build it", "model": "claude-opus-5-5" })),
        row(json!({ "id": "a2", "task": "  " })),
        row(json!({ "id": "a3", "task": "look" })),
    ];
    assert_eq!(agent_format::agent_ref(&rows[0], None), "a1 [Opus 5.5]");
    assert_eq!(agent_format::agent_ref(&rows[1], None), format!("a2 {}", agent_format::MODEL_UNKNOWN));
    assert_eq!(agent_format::status_only_agents(&rows).len(), 1);
    assert_eq!(agent_format::unlabelled_agents(&rows, None).len(), 1);
}

#[test]
fn a_summary_javascript_keeps_is_found_under_its_name() {
    let dir = fixture("drafts");
    let root = path(&dir);
    let env = Env::from_pairs([("CLAUDE_KIT_TURN_STATE", root.as_str())]);
    let asked = [
        json!([{ "question": "  Which ROOF\u{a0}shape, Été?\n", "options": [{ "label": "Gable" }, { "label": "Hip | flat" }] }]),
        json!([{ "question": "ΟΔΟΣ İstanbul ß 🏠", "options": [{}, null] }, { "question": 5 }]),
        json!([]),
    ];
    let kept = |i: usize| format!("summary {i}");
    let cases: Vec<Value> = asked.iter().enumerate().map(|(i, q)| json!(["recordSummary", [q, kept(i), NOW]])).collect();
    assert_eq!(javascript(&cases, &[("CLAUDE_KIT_TURN_STATE", &root)]), vec![json!(true); asked.len()]);
    for (i, questions) in asked.iter().enumerate() {
        assert_eq!(summary_drafts::draft_summary(questions, NOW + 1, &env), kept(i), "{questions}");
    }
    assert_eq!(summary_drafts::draft_summary(&asked[0], NOW + summary_drafts::SUMMARY_TTL_MS, &env), "");
    assert_eq!(summary_drafts::draft_summary(&json!([{ "question": "never asked" }]), NOW, &env), "");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn written_records_read_back_in_javascript() {
    let dir = fixture("records");
    let root = path(&dir);
    let env = Env::from_pairs([("CLAUDE_KIT_REAP_STAMP_DIR", root.as_str())]);
    let tickets = vec!["K-T2".to_string(), "K-T1".to_string()];
    let row = queued_dispatch::Queued { tickets: &tickets, blocked_by: "w1", scope: "s", brief: "first" };
    let id = queued_dispatch::queue_dispatch(&root, &row, "2026-12-24T00:00:00.000Z", &env);
    assert_eq!(id, "q-w1-K-T1+K-T2");
    queued_dispatch::queue_dispatch(&root, &queued_dispatch::Queued { brief: "second", ..row }, "2026-12-24T00:00:01.000Z", &env);
    let queued = queued_dispatch::read_queued(&root);
    assert_eq!((queued.len(), queued[0]["brief"].as_str()), (1, Some("second")));

    process_failure_filings::record_filing("s1", "g", "K-T1", 10, &env);
    process_failure_filings::settle_filings("s1", 20, &env);
    process_failure_filings::record_filing("s1", "g", "K-T2", 30, &env);
    process_failure_filings::record_filing("s2", "", "K-T3", 40, &env);
    let pending = process_failure_filings::pending_filings("s1", &env);
    assert_eq!(pending, vec![json!({ "at": 30, "gate": "g", "id": "K-T2" })]);
    assert_eq!(process_failure_filings::filing_entries(&env).len(), 2);

    let turns = TurnStore { dir: path(&dir.join("turns")), uid: None, dry_run: false };
    uat_day::note_activity(&turns, &root, NOW);
    assert!(uat_day::uat_status(&turns, &root, NOW).is_none());
    for beat in 1..=25 {
        uat_day::note_activity(&turns, &root, NOW + beat * HOUR);
    }
    uat_day::note_activity(&turns, &root, NOW + 40 * HOUR);
    let status = uat_day::uat_status(&turns, &root, NOW).expect("counted work");
    let now = NOW + 40 * HOUR;
    let ours = json!([
        [status.last, status.work_ms as i64, status.over],
        uat_day::orient_line(&turns, &root, now),
        uat_day::due_line(&turns, &root, now),
        uat_day::stop_check(&turns, &root, "done", false, now, &|| "foot".to_string())
    ]);
    assert_eq!(status.work_ms as i64, 25 * HOUR);
    agree(
        &[
            (json!(["uat", [root, now]]), ours),
            (json!(["queued", [root]]), json!(queued)),
            (json!(["filings", ["s1"]]), json!(pending)),
        ],
        &[("CLAUDE_KIT_REAP_STAMP_DIR", root.as_str()), ("CLAUDE_KIT_TURN_STATE", turns.dir.as_str())],
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn reaper_state_shells_and_scratch_copies_on_a_fixture() {
    let dir = fixture("shells");
    let root = path(&dir);
    let env = Env::from_pairs([
        ("CLAUDE_KIT_REAP_STAMP_DIR", root.as_str()),
        ("CLAUDE_KIT_TASKS_BASE", root.as_str()),
        ("CLAUDE_KIT_TRANSCRIPTS_BASE", root.as_str()),
    ]);
    assert!(reap_state::take_report(&env).is_empty());
    reap_state::write_report(&["a".to_string(), "b".to_string()], &env).expect("a report");
    assert_eq!(reap_state::take_report(&env), ["a", "b"]);
    assert!(reap_state::take_report(&env).is_empty());
    let stamp = reap_state::reap_stamp_path(&env).expect("a path");
    fs::write(&stamp, "50").expect("a stamp");
    assert_eq!((reap_state::last_reap_ms(&stamp, 100), reap_state::last_reap_ms(&stamp, 10)), (50.0, 0.0));

    let tasks = dir.join("proj").join("sess").join("tasks");
    let hashed = dir.join("x9").join("sess").join("tasks");
    fs::create_dir_all(&tasks).expect("tasks");
    fs::create_dir_all(&hashed).expect("tasks");
    fs::write(tasks.join("babc123.output"), "running").expect("output");
    fs::write(tasks.join("bdone12.output"), "x\n[exited with code 0]\n").expect("output");
    fs::write(hashed.join("bhash12.output"), "running").expect("output");
    let commands = HashMap::from([("babc123".to_string(), "sleep 9".to_string())]);
    let later = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("a clock").as_millis() as i64 + HOUR;
    let skip = |_: &str| false;
    let query = orphan_shells::OrphanQuery { project: "proj", session: Some("sess"), ids: None, min_age_min: 30, commands: &commands, now_ms: later, skip: &skip };
    let found = orphan_shells::orphan_shells(&query, &env);
    let mut ids: Vec<&str> = found.iter().map(|o| o.id.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(ids, ["babc123", "bhash12"]);

    // Another folder of the session counts when the folders are next looked for, before its shell is 30 minutes old.
    let moved = dir.join("y9").join("sess").join("tasks");
    fs::create_dir_all(&moved).expect("tasks");
    fs::write(moved.join("bmoved1.output"), "running").expect("output");
    let count = |now_ms: i64| orphan_shells::orphan_shells(&orphan_shells::OrphanQuery { now_ms, ..query }, &env).len();
    assert_eq!((count(later + 1), count(later + 10 * 60_000)), (2, 3));
    // A query for shells of any age looks each time.
    fs::remove_dir_all(dir.join("y9")).expect("removed");
    fs::create_dir_all(dir.join("z9").join("sess").join("tasks")).expect("tasks");
    fs::write(dir.join("z9").join("sess").join("tasks").join("bnew1234.output"), "running").expect("output");
    let any_age = orphan_shells::OrphanQuery { now_ms: later + 10 * 60_000 + 1, min_age_min: 0, ..query };
    assert!(orphan_shells::orphan_shells(&any_age, &env).iter().any(|shell| shell.id == "bnew1234"));
    // A shell the remembered folders do not hold is looked for everywhere.
    let late = dir.join("w9").join("sess").join("tasks");
    fs::create_dir_all(&late).expect("tasks");
    fs::write(late.join("blate12.output"), "running").expect("output");
    let wanted = vec!["blate12".to_string()];
    let by_id = orphan_shells::OrphanQuery { ids: Some(&wanted), ..any_age };
    assert_eq!(orphan_shells::orphan_shells(&by_id, &env).iter().map(|shell| shell.id.as_str()).collect::<Vec<_>>(), ["blate12"]);

    let transcript = dir.join("t.jsonl");
    let use_line = json!({ "message": { "content": [{ "type": "tool_use", "name": "Bash", "id": "u1", "input": { "command": "make" } }] } });
    let result = json!({ "message": { "content": [{ "type": "tool_result", "tool_use_id": "u1", "content": "moved to the background (ID: bzz1234)" }] } });
    fs::write(&transcript, format!("{use_line}\nnot json\n{result}\n")).expect("a transcript");
    assert_eq!(orphan_shells::shell_commands(&path(&transcript), &env), HashMap::from([("bzz1234".to_string(), "make".to_string())]));

    let scratch = dir.join("scratch");
    for name in [".kit-verify-ab12-1", ".kit-verify-ab12-2", "kept"] {
        fs::create_dir_all(scratch.join(name)).expect("a copy");
    }
    let stopped = std::cell::RefCell::new(Vec::new());
    let removed = runtime_publish_guard::sweep_scratch(&path(&scratch), &|pid| pid == 2, &|dirs| stopped.borrow_mut().extend_from_slice(dirs));
    assert_eq!((removed, stopped.borrow().len()), (vec![".kit-verify-ab12-1".to_string()], 1));
    assert!(scratch.join(".kit-verify-ab12-2").exists() && scratch.join("kept").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn store_files_runs_and_tree_tags_on_a_fixture() {
    let dir = fixture("store");
    let root = path(&dir);
    let red = dir.join(".ai").join(red_by_design::RED_DIR);
    fs::create_dir_all(&red).expect("entries");
    fs::write(red.join("a.md"), "---\ntest: \"a\"\ndecided_by: [K-D1, K-T2]\nreason: \"r\"\ndate: 2026-12-01\n---\n").expect("an entry");
    fs::write(red.join("b.md"), "no frontmatter").expect("an entry");
    let entries = red_by_design::read_entries(&root);
    assert_eq!((entries.len(), entries[0].owner.as_str(), entries[0].decided_by.len()), (1, "unsigned", 2));
    let day = crate::js::date_parse("2026-12-24", 0).expect("a date");
    assert_eq!(red_by_design::age_days(&entries[0], day), Some(23));

    let env = Env::from_pairs([("HOME", root.as_str()), ("USERPROFILE", root.as_str())]);
    fs::create_dir_all(dir.join(".git")).expect("a repo");
    let brief = json!({ "prompt": format!("work [tree: \"{root}\"] now") });
    assert_eq!(dispatch_target::dispatch_target("session", &brief, &env).source, dispatch_target::TREE_FROM_TAG);
    let prose = json!({ "prompt": format!("work in {root}") });
    assert_eq!(dispatch_target::dispatch_target_root("session", &prose, &env), "session");

    let runs = dir.join("runs");
    fs::create_dir_all(&runs).expect("runs");
    fs::write(runs.join("j2.json"), json!({ "startedAt": "2026-12-02" }).to_string()).expect("a run");
    let job = json!({ "id": "j1", "fin": { "ts": "2026-12-01" } });
    let jobs = [job.clone(), json!({ "id": "j2" })];
    assert!(handback_seen::seen_by_agent(&root, &json!({}), &job, &jobs, &env));
    assert!(!handback_seen::seen_by_agent(&root, &json!({}), &job, &jobs[..1], &env));
    assert!(!handback_seen::resumed_and_live(&json!({ "ts": "2026-12-01" }), NOW, &env));
    let _ = fs::remove_dir_all(&dir);
}
