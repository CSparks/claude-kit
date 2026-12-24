use std::fs;

use kit_base::Env;
use serde_json::{json, Value};

use super::agent_outcome::{declared_job, last_context_tokens, outcome_from_response, outcome_from_transcript};
use super::assistant_text::{assistant_blocks_of, assistant_text_of, Kind};
use super::block_once::{clear_sighting, first_sighting};
use super::cap_routing::project_table;
use super::dispatch_readonly::{declared_read_only, owns_work, read_only_dispatch, read_only_row, read_only_type};
use super::framework_first::{crate_names, framework_citation_ok, framework_first_message, geometry_words, FirstMessage};
use super::frameworks::{framework_section, frameworks_for, parse_framework, used_by};
use super::lessons::{lesson_headings, lesson_ids, lessons_section};
use super::q_inbox::age_days;
use crate::registry::read_registry;
use crate::runtime_pin::{live_users, pin_runtime, runtime_tag, unpin_runtime};
use crate::tickets::model_tag::Definitions;

const DOC: &str = "---\nname: demo-engine\ntitle: demo-engine — the contract\ndetect:\n  submodule: demo-engine\n  paths:\n    - vendor/demo-engine\n    - engine/demo\n  cargo: demo-core\n---\n\n- A rule that binds every consumer.\n";

pub(super) fn scratch(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("kit-fw-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.to_string_lossy().into_owned()
}

fn put(root: &str, rel: &str, text: &str) -> String {
    let path = std::path::Path::new(root).join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

#[test]
fn a_framework_doc_binds_only_the_repos_that_show_a_signal() {
    let parsed = parse_framework(DOC).unwrap();
    assert_eq!(parsed.name.as_deref(), Some("demo-engine"));
    assert_eq!(parsed.title.as_deref(), Some("demo-engine — the contract"));
    assert_eq!(parsed.cargo.as_deref(), Some("demo-core"));
    assert_eq!(parsed.paths, ["vendor/demo-engine", "engine/demo"]);
    assert!(parsed.body.contains("binds every consumer"));
    assert!(parse_framework("just prose").is_none());

    let docs = scratch("docs");
    put(&docs, "demo-engine.md", DOC);
    put(&docs, "broken.md", "no frontmatter here");
    for (name, rel, text) in [("path", "engine/demo/x", ""), ("sub", ".gitmodules", "path = demo-engine\n"), ("cargo", "Cargo.toml", "demo-core = \"1\"\n")] {
        let repo = scratch(name);
        put(&repo, rel, text);
        assert!(used_by(&repo, &parsed), "{name}");
        assert_eq!(frameworks_for(&repo, &docs).len(), 1);
        assert!(framework_section(&repo, &docs).starts_with("--- FRAMEWORK CONTRACT: demo-engine — the contract (BINDING"));
    }
    let web = scratch("web");
    put(&web, "Cargo.toml", "serde = \"1\"\n");
    assert!(frameworks_for(&web, &docs).is_empty());
    assert!(frameworks_for(&web, &format!("{web}/nope")).is_empty());
    assert_eq!(framework_section("", &docs), "");
}

#[test]
fn lessons_and_the_crate_index_are_read() {
    let repo = scratch("lessons");
    let ledger = put(&repo, "L.md", "# T\r\n## Render [done]\r\n### L-R01 one [open]\r\n### L-R01 again\r\n#### deeper\r\n");
    assert_eq!(lesson_ids(&ledger), ["L-R01"]);
    assert_eq!(lesson_headings(&ledger), ["Render", "L-R01 one", "L-R01 again"]);
    let mut framework = parse_framework("---\nname: f\nlessons: L.md\ncrates: C.md\n---\nb\n").unwrap();
    assert_eq!(lessons_section(&repo, &framework).len(), 5);
    let index = put(&repo, "C.md", "| `rg-road` | x |\n| `rg-mesh` | y |\n|`rg-road`|\n");
    let names = crate_names(&index);
    assert_eq!(names, ["rg-road", "rg-mesh"]);
    assert!(framework_citation_ok("read (rg-road), surface", &names));
    assert!(framework_citation_ok("None apply: docs only", &names));
    assert!(!framework_citation_ok("none apply", &names));
    assert!(!framework_citation_ok("  ", &names));
    assert_eq!(geometry_words("Kerbs and [paths: a] the MESH, [maintainer-words: \"the road\"] kerbs"), ["kerbs", "mesh", "road"]);
    framework.name = Some("rapid".into());
    let message = framework_first_message(&FirstMessage { subject: "plan", framework: &framework, names: &names, said: "", footer: "F", matched: &[] });
    assert!(message.contains("e.g. rg-road, rg-mesh>") && message.contains("  cited: nothing") && message.ends_with("\n\nF"));
}

#[test]
fn outcomes_come_from_responses_and_transcripts() {
    assert_eq!(declared_job("do it [job: Targeted-Change] now"), "targeted-change");
    assert_eq!(declared_job("no token here"), "");
    let sync = json!({ "resolvedModel": "claude-sonnet-5-5", "totalDurationMs": 90920, "totalTokens": 28099, "totalToolUseCount": 18, "content": "x" });
    assert_eq!(Value::Object(outcome_from_response(&sync)).to_string(), r#"{"resolvedModel":"claude-sonnet-5-5","durationMs":90920,"tokens":28099,"toolCalls":18}"#);
    assert!(outcome_from_response(&json!("nope")).is_empty());

    let row = |id: &str, at: &str, usage: [u32; 4], tool: &str| {
        let usage = json!({ "input_tokens": usage[0], "cache_creation_input_tokens": usage[1], "cache_read_input_tokens": usage[2], "output_tokens": usage[3] });
        json!({ "type": "assistant", "timestamp": at, "uuid": "u", "message": { "id": id, "model": "claude-sonnet-5-5", "usage": usage, "content": [{ "type": "tool_use", "id": tool }] } }).to_string()
    };
    let dir = scratch("outcome");
    let rows = [
        row("m1", "2026-10-06T00:00:00.000Z", [2, 100, 0, 10], "t1"),
        row("m1", "2026-10-06T00:00:01.000Z", [2, 100, 0, 10], "t2"),
        row("m2", "2026-10-06T00:01:00.000Z", [1, 5, 200, 30], "t2"),
        "not json".to_string(),
    ];
    let path = put(&dir, "agent.jsonl", &rows.join("\n"));
    let outcome = Value::Object(outcome_from_transcript(&path)).to_string();
    assert_eq!(outcome, r#"{"resolvedModel":"claude-sonnet-5-5","durationMs":60000,"tokens":236,"outputTokens":40,"toolCalls":2}"#);
    assert_eq!(last_context_tokens(&path), Some(236.0));
    assert!(outcome_from_transcript(&format!("{dir}/gone.jsonl")).is_empty());
}

#[test]
fn narration_is_prose_and_plain_thinking_is_not() {
    let content = json!([
        { "type": "thinking", "thinking": "shown", "signature": "bmFycmF0aW9u" },
        { "type": "thinking", "thinking": "hidden", "signature": "b3RoZXI=" },
        { "type": "thinking", "thinking": "  ", "signature": "bmFycmF0aW9u" },
        { "type": "tool_use" },
        { "type": "text", "text": "said" }
    ]);
    let kinds: Vec<Kind> = assistant_blocks_of(&content).iter().map(|b| b.kind).collect();
    assert_eq!(kinds, [Kind::Narration, Kind::Text]);
    assert_eq!(assistant_text_of(&content), "shown\nsaid");
    assert_eq!(assistant_text_of(&json!("plain")), "plain");
    assert_eq!(assistant_text_of(&json!(7)), "");
}

#[test]
fn a_finding_blocks_once_and_a_dry_run_records_nothing() {
    let temp = scratch("once");
    let env = Env::from_pairs([("HOME", temp.as_str()), ("USERPROFILE", temp.as_str())]);
    let dry = Env::from_pairs([("HOME", temp.as_str()), ("USERPROFILE", temp.as_str()), ("CLAUDE_KIT_GATE_DRY_RUN", "1")]);
    assert!(first_sighting("s", "a", &dry));
    assert!(first_sighting("s", "a", &env));
    assert!(!first_sighting("s", "a", &env));
    assert!(first_sighting("s", "b", &env));
    clear_sighting("s", &env);
    assert!(first_sighting("s", "b", &env));
}

#[test]
fn the_capture_date_in_a_name_wins_over_the_file_time() {
    let day = 86_400_000;
    // 2026-10-15T12:00:00Z
    let now = 1_792_065_600_000;
    assert_eq!(age_days("2026-10-12-1200-x.md", None, now), Some(3.0));
    assert_eq!(age_days("2026-09-42.md", None, now), Some(3.5));
    assert_eq!(age_days("note.md", Some((now - day) as f64), now), Some(1.0));
    assert_eq!(age_days("2027-01-01.md", None, now), Some(0.0));
    assert_eq!(age_days("note.md", None, now), None);
}

#[test]
fn a_delegation_is_read_only_by_type_definition_or_declaration() {
    let repo = scratch("readonly");
    put(&repo, ".claude/agents/reader.md", "---\ntools: Read, Grep\n---\n");
    put(&repo, ".claude/agents/writer.md", "---\ntools: Read, edit\n---\n");
    let env = Env::from_pairs([("HOME", repo.as_str()), ("USERPROFILE", repo.as_str())]);
    let definitions = Definitions { env: &env, kit_root: &repo };
    assert!(read_only_type(&definitions, &repo, "kit:Explore"));
    assert!(read_only_type(&definitions, &repo, "reader"));
    assert!(!read_only_type(&definitions, &repo, "writer"));
    assert!(!read_only_type(&definitions, &repo, "unknown"));
    assert_eq!(declared_read_only("x [Read-Only:  research ] y"), "research");
    assert!(read_only_dispatch(&definitions, &repo, "writer", "[read-only: why]"));
    assert!(read_only_row(&definitions, &repo, &json!({ "readOnly": "why", "scope": "writer" })));
    assert!(owns_work(&definitions, &repo, &json!({ "scope": "patch-worker" })));
    assert!(!owns_work(&definitions, &repo, &json!({ "scope": "reader" })));
}

#[test]
fn every_registered_store_is_routed_by_name_and_key() {
    let dir = scratch("routing");
    put(&dir, "Alpha/.ai/config.yml", "ids:\n  key: ALP\n");
    let registry = put(&dir, "registry.json", &json!({ "projects": { "Alpha": format!("{dir}/Alpha") } }).to_string());
    let table = project_table(&read_registry(&registry));
    assert_eq!(table.len(), 1);
    assert_eq!((table[0].key.as_str(), table[0].aliases.clone()), ("ALP", vec!["alpha".to_string(), "alp".to_string()]));
}

#[test]
fn a_runtime_copy_is_pinned_and_a_checkout_is_not() {
    let dir = scratch("pin");
    let copy = format!("{dir}/0123abc");
    assert_eq!(pin_runtime(&dir, 7, "now").unwrap(), None);
    let mark = pin_runtime(&copy, 7, "2026-10-15T12:00:00.000Z").unwrap().unwrap();
    put(&copy, ".in-use/999999", "dead");
    put(&copy, ".in-use/junk", "x");
    assert_eq!(live_users(&copy, &|pid| pid == 7), [7]);
    unpin_runtime(&mark);
    assert!(live_users(&copy, &|_| true) == [999_999]);
    assert_eq!((runtime_tag(&copy), runtime_tag(&dir)), ("0123abc".to_string(), "repo".to_string()));
}
