//! One node process answers every case; each answer must equal this folder's.

use std::io::Write;
use std::process::{Command, Stdio};

use kit_base::clock::Clock;
use kit_base::Env;
use serde_json::{json, Value};

use super::{kit_root, Fixture};
use crate::tickets::agent_roster::{read_agents, record_agent, update_agent, Row};
use crate::tickets::check_fault::{take_pending_faults, Ending, Fault, Faults};
use crate::tickets::dispatch_ladder::{capability_freshness, parse_ladder, Ladder};
use crate::tickets::frontmatter::{field, frontmatter_block, list_field, split_frontmatter, strip_comment};
use crate::tickets::gate_tokens::{printed, TOKENS};
use crate::tickets::id_utils::{check_ids, compare_ids, max_store_num, read_id_config, regression_remedy, scan_stores};
use crate::tickets::lapse_rule::{human_aliases, lapse_verdict};
use crate::tickets::md_body::{append_paragraph, append_under_section, replace_section, split_history};
use crate::tickets::model_tag::{is_known_model, model_display, strip_model_tag};
use crate::tool_writes::*;
use crate::turn_state::TurnStore;

const NOW: i64 = 1_790_000_000_000;

fn frontmatter_case(text: &str) -> (Value, Value) {
    let keys = ["id", "status", "labels", "superseded_by", "files", "title", "absent"];
    let fm = frontmatter_block(text);
    let split = split_frontmatter(text).map(|s| json!({"open": s.open, "fm": s.fm, "close": s.close, "rest": s.rest}));
    let want = json!({
        "split": split, "comment": strip_comment(text),
        "fields": keys.map(|k| field(fm, k)), "lists": keys.map(|k| list_field(fm, k)),
    });
    (json!(["frontmatter", text, keys]), want)
}

fn body_cases(body: &str) -> Vec<(Value, Value)> {
    let (region, tail) = split_history(body);
    vec![
        (json!(["under", body, "History", "- line"]), json!(append_under_section(body, "History", "- line"))),
        (json!(["paragraph", body, "Notes", "text"]), json!(append_paragraph(body, "Notes", "text"))),
        (json!(["history", body]), json!([region, tail])),
        (json!(["replace", body, "Notes", "new\nlines\n\n"]), json!(replace_section(body, "Notes", "new\nlines\n\n"))),
    ]
}

fn lapse_case(text: &str) -> (Value, Value) {
    let humans = human_aliases("chris", &[]);
    let v = lapse_verdict(text, NOW, &humans);
    let want = json!({"status": v.status, "eligible": v.eligible, "idleDays": v.idle_days, "feedback": v.feedback, "reason": v.reason});
    let names: Vec<&String> = humans.iter().collect();
    (json!(["lapse", text, NOW, names]), want)
}

fn ids_case(store: &Fixture) -> (Value, Value) {
    for (rel, text) in [
        (".ai/config.yml", "ids:\n  key: \"HOD\"\n  pad: 3\n"),
        (".ai/tickets/HOD-T045-a.md", "---\nid: HOD-T045\ntype: regression\nstatus: done\n---\n"),
        (".ai/tickets/HOD-T045-b.md", "---\r\nid: HOD-T045\r\n---\r\n"),
        (".ai/tickets/archive/HOD-T050-c.md", "---\nid: HOD-T099\ntype: regression\nstatus: doing\n---\n"),
        (".ai/tickets/INDEX.md", "board"),
        (".ai/notes/HOD-T163-proposal.md", "no frontmatter"),
        (".ai/decisions/D-010-old.md", "---\nstatus: x\n---\n"),
        (".ai/.cache/HOD-T900.md", "hidden"),
        (".ai/reminders/REM-001.md", "rem"),
        (".ai/zeta/HOD-E002.md", "---\nid: HOD-E002\n---\n"),
    ] {
        store.write(rel, text);
    }
    let ai = store.path.join(".ai");
    let found = check_ids(&ai).unwrap();
    let config = read_id_config(&ai);
    let want = json!({
        "items": scan_stores(&ai).unwrap().iter().map(|i| json!([i.id, i.sub, i.file, i.fm_id, i.file_id])).collect::<Vec<_>>(),
        "duplicates": found.duplicates.iter().map(|d| json!({"id": d.id, "files": d.files})).collect::<Vec<_>>(),
        "mismatches": found.mismatches.iter().map(|m| json!([m.file, m.fm_id, m.file_id])).collect::<Vec<_>>(),
        "gaps": found.regression_gaps.iter().map(|g| json!([g.id, g.file, g.rel, g.reason])).collect::<Vec<_>>(),
        "remedy": regression_remedy(&found.regression_gaps),
        "config": {"key": config.key, "pad": config.pad},
        "max": (["tickets", "decisions", "notes"].map(|s| max_store_num(&ai, s).unwrap())),
    });
    (json!(["ids", store.text()]), want)
}

fn ladder_case(root: &str, config: &str) -> (Value, Value) {
    let ladder = parse_ladder(config);
    let fresh = capability_freshness(&ladder, NOW)
        .map(|f| json!({"newest": f.newest, "oldest": f.oldest, "oldestJob": f.oldest_job, "ageDays": f.age_days}));
    let want = json!({
        "jobs": ladder.jobs, "defaultJob": ladder.default_job, "aliases": ladder.aliases,
        "refreshDays": ladder.refresh_days, "fresh": fresh,
    });
    (json!(["ladder", root, NOW]), want)
}

fn model_case(raw: &str, ladder: &Ladder) -> (Value, Value) {
    let ladder = Some(ladder);
    let want = json!([model_display(raw, ladder), is_known_model(raw, ladder), strip_model_tag(raw, ladder)]);
    (json!(["model", raw]), want)
}

fn tokens_case() -> (Value, Value) {
    let mut texts: Vec<String> = TOKENS.iter().map(|t| printed(t, Clock::system()).0).collect();
    texts.extend(
        ["[job:\u{a0}fix ]", "[JOB: a-b]", "[tree: ]", "[paths: *]", "[tests: periodic batch ]", "[tests: none]", "[allow-fable]",
         "[allow-fables]", "[options-checked: none apply:  x]", "[options-checked: none apply]", "[options-checked: see KIT-D012]",
         "[model-refresh: 2026-12-24]", "[reuses:\u{feff}]", "[read-only:   ]", "[conformance: not affected - why]", "no tag"]
            .map(str::to_string),
    );
    let want: Vec<Value> = TOKENS
        .iter()
        .map(|t| {
            let (form, meaning) = printed(t, Clock::system());
            json!([t.key, t.name, form, meaning, texts.iter().map(|x| t.is_in(x)).collect::<Vec<_>>()])
        })
        .collect();
    (json!(["tokens", texts]), json!(want))
}

fn predicted_cases() -> Vec<(Value, Value)> {
    let cases = [
        (Some("a\r\nb\r\nc"), json!({"old_string": "b\n", "new_string": "$& x\n"})),
        (Some("aaa"), json!({"old_string": "a", "new_string": "bb", "replace_all": true})),
        (Some("abc"), json!({"old_string": "", "new_string": "-"})),
        (Some("abc"), json!({"old_string": "", "new_string": "-", "replace_all": true})),
        (Some("abc"), json!({"old_string": "zz", "new_string": "-"})),
        (Some("abc"), json!({"old_string": "a"})),
        (None, json!({"old_string": "a", "new_string": "b"})),
        (None, json!({"content": "x\u{e9}\n"})),
        (Some("abc"), json!({})),
    ];
    cases.into_iter().map(|(current, input)| (json!(["predicted", current, input]), json!(predicted_hashes(current, &input)))).collect()
}

/// A ledger this side writes, read back by the JavaScript.
fn ledger_cases(repo: &Fixture, turns: &TurnStore, env: &Env) -> Vec<(Value, Value)> {
    let root = repo.text();
    let file = repo.write("a.rs", "one\r\ntwo\r\n");
    record_predicted_write(turns, &root, "a.rs", &file, &json!({"content": "one\r\ntwo\r\n"}), "s|w", NOW, env);
    record_tool_write(turns, &root, "a.rs", &hash_of(b"one\r\ntwo\r\n"), NOW + 1, "s|w", false);
    repo.write("b.rs", "other");
    record_predicted_write(turns, &root, "b.rs", &repo.path.join("b.rs"), &json!({"content": "mine"}), "s|w", NOW, env);
    record_tool_write(turns, &root, "b.rs", &hash_of(b"other"), NOW + 1, "s|w", true);
    let mut out = Vec::new();
    for (rel, content, writer) in [("a.rs", &b"one\r\ntwo\r\n"[..], "s|w"), ("a.rs", b"one\r\ntwo\r\n", "t|x"), ("b.rs", b"other", "t|x")] {
        let hashes = vec![hash_of(content)];
        let since = NOW + 4000;
        let want = json!([
            tool_write_proves(turns, &root, rel, since, &hashes, writer, false),
            tool_write_proves(turns, &root, rel, since, &hashes, writer, true),
            holds_last_tool_write(turns, &root, rel),
            last_save_was_tool_write(turns, &root, rel),
            content_hash_variants(&root, rel),
            clean_writers(turns, &root, rel, &hashes[0]),
        ]);
        out.push((json!(["ledger", root, rel, since, hashes, writer]), want));
    }
    out
}

fn row(value: Value) -> Row {
    value.as_object().cloned().unwrap()
}

fn roster_case(repo: &Fixture, ladder: &Ladder) -> (Value, Value) {
    let root = repo.text();
    let ladder = Some(ladder);
    let env = &Env::empty(cfg!(windows));
    record_agent(&root, &row(json!({"id": "a1", "status": "in-flight", "task": "fix", "model": "opus"})), NOW, ladder, env);
    record_agent(&root, &row(json!({"id": "a2", "status": "done", "model": "claude-fable-5"})), NOW - 5000, ladder, env);
    update_agent(&root, &json!("a1"), &row(json!({"status": "done", "summary": "green"})), NOW + 1000, ladder, env);
    record_agent(&root, &row(json!({"id": "a1", "status": "in-flight", "note": "late"})), NOW + 2000, ladder, env);
    record_agent(&root, &row(json!({"id": "a1", "resumed": true})), NOW + 3000, ladder, env);
    record_agent(&root, &row(json!({"id": "a3", "ts": "2026-10-01T00:00:00.000Z"})), NOW, ladder, env);
    (json!(["roster", root]), json!(read_agents(&root, 400, None)))
}

fn pending_case(env: &Env) -> (Value, Value) {
    let mut faults = Faults::default();
    let fault = Fault { gate: "g".into(), check: "c".into(), name: String::new(), message: "boom \"q\"\nmore".into(), stack: String::new() };
    faults.check_fault(fault.clone());
    faults.check_fault(fault);
    let ending = Ending { code: 0, event: "Stop", session: "s/é", written_before: false, held: "" };
    faults.announce(env, &["KIT-T1".to_string(), "KIT-T1".to_string()], ending);
    let kept = take_pending_faults(env, "s/é");
    assert_eq!(kept.len(), 1);
    faults.check_fault(Fault { gate: "g".into(), check: "d".into(), name: "TypeError".into(), message: "x".into(), stack: String::new() });
    let text = faults.announce(env, &[], ending).stderr.trim_end().to_string();
    (json!(["pending", "s/é"]), json!([text]))
}

#[test]
fn every_case_agrees_with_the_javascript() {
    let root = kit_root();
    let fixture = Fixture::new("compare");
    let repo = Fixture::new("compare-repo");
    let store = Fixture::new("compare-store");
    let config = std::fs::read_to_string(format!("{root}/.ai/config.yml")).unwrap();
    let ladder = parse_ladder(&config);
    let turns = TurnStore { dir: fixture.path.join("turns").to_string_lossy().into_owned(), uid: None, dry_run: false };
    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_TURN_STATE", &turns.dir);
    env.set("CLAUDE_HOME", &fixture.path.join("home").to_string_lossy());
    env.set("CLAUDE_KIT_REGISTRY", &fixture.path.join("registry.json").to_string_lossy());
    env.remove("CLAUDE_KIT_LADDER_ROOT");

    let odd = "dispatch:\n  refresh_days: 9\n  jobs:\n    a-b:\n      family: opus   # note\n      explicit_only: true\n      evidence: \"2026-10-01\"\n# c\n\n      use: x: y, z\n  default_job:\n    \"*\": a-b\n    bug: a-b\n  aliases:\n    Opus: claude-opus-5-5\nother: 1\n";
    let odd_root = Fixture::new("compare-ladder");
    odd_root.write(".ai/config.yml", odd);
    let crlf = Fixture::new("compare-crlf");
    crlf.write(".ai/config.yml", &odd.replace('\n', "\r\n"));

    let mut cases = vec![
        frontmatter_case("---\nid: GG-T001\nstatus: \"review\" # c\nlabels: [ui, a#b, 'c']\nsuperseded_by:   # none\n---\n\nbody"),
        frontmatter_case("\u{feff}---\r\nid: GG-T003\r\nfiles: []\r\ntitle: a # b\r\n---\r\n\r\nbody"),
        frontmatter_case("no block\nid: x"),
    ];
    for body in [
        "# T\n\n## Notes\n\n## History\n- a\n",
        "## Notes\nheld\n\n## History  \n- a\n\n## Tail\nz",
        "no sections   \n\n",
        "## Notes\r\n\r\n## History\r\n- a\r\n",
    ] {
        cases.extend(body_cases(body));
    }
    for text in [
        "---\nstatus: review\nupdated: 2026-09-01T00:00:00Z\n---\n## History\n- [2026-09-01 10:00] (status) doing → review\n",
        "---\nstatus: review\n---\n## History\r\n- [2026-09-01] (status) doing → review\r\n- [2026-09-02 09:00] (comment) Chris: seen\r\n",
        "---\nstatus: review\nupdated: 2026-09-21T12:30:00.500Z\n---\n",
        "---\nstatus: review\n---\n## History\n- [2026-09-01 10:00] (asked again) x\n",
        "---\nstatus: todo\n---\n",
        "nothing",
    ] {
        cases.push(lapse_case(text));
    }
    let mut ids = ["KIT-T1000", "KIT-T999", "KIT-D9", "kit-T1", "S2-T001", "D-010", "R045", "KIT_T5", "abc", "ABC", "a-b", "a.b", "Z9"];
    let unsorted = ids;
    ids.sort_by(|a, b| compare_ids(a, b));
    cases.push((json!(["sortIds", unsorted]), json!(ids)));
    cases.push(ids_case(&store));
    cases.push(ladder_case(&root, &config));
    cases.push(ladder_case(&odd_root.text(), odd));
    cases.push(ladder_case(&crlf.text(), &odd.replace('\n', "\r\n")));
    for raw in [
        "", "  opus  ", "OPUS", "sonnet", "haiku", "fable", "claude-opus-5", "claude-opus-5-20260101", "claude-opus-5[1m]",
        "us.anthropic.claude-sonnet-5-v1:0", "claude-nova-7-2", "gpt-5", "banana", "local-qwen", "opus 5.5", "sonnet55",
        "[Opus 5.5] Build it", "[claude-opus-5] x", "[CRX-T024] fix", "[gpt-5]  y", "[WIP] z", "opus[1m]",
    ] {
        cases.push(model_case(raw, &ladder));
    }
    cases.push(tokens_case());
    cases.extend(predicted_cases());
    cases.extend(ledger_cases(&repo, &turns, &env));
    cases.push(roster_case(&repo, &ladder));
    cases.push(pending_case(&env));

    let asked: Vec<&Value> = cases.iter().map(|(ask, _)| ask).collect();
    let script = format!("{}/src/tickets/tests/compare.mjs", env!("CARGO_MANIFEST_DIR"));
    let mut child = Command::new("node")
        .arg(script)
        .env_clear()
        .envs(env.iter())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(serde_json::to_string(&asked).unwrap().as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let answers: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answers.len(), cases.len());

    let different: Vec<String> = cases
        .iter()
        .zip(&answers)
        .filter(|((_, ours), theirs)| !same(ours, theirs))
        .map(|((ask, ours), theirs)| format!("ask  {ask}\nrust {ours}\njs   {theirs}"))
        .collect();
    assert!(different.is_empty(), "{} of {} differ:\n{}", different.len(), cases.len(), different.join("\n\n"));
    println!("{} cases agree", cases.len());
}

/// Equal values; a whole float and the same integer count as equal.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}
