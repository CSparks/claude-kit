//! The one-line notices and the lines that need no database, each on a fixture where it speaks.

mod common;

use common::Fixture;
use hook_orient::{concerns, cost, notices};
use hook_parity::node;
use serde_json::json;

#[test]
fn a_composed_file_built_from_older_sources_is_named_first() {
    let fixture = Fixture::new("lines-composed");
    fixture.dir.write("kit/user-config/CLAUDE.global.md", "rule one\n");
    fixture.dir.write("home/.claude/private/CLAUDE.md", "mine\n");
    fixture.dir.write("home/.claude/CLAUDE.md", "# composed, no stamp\n");
    let call = fixture.call().kit_root(&fixture.dir.path("kit")).build();
    let warning = notices::composed::warning(&call).expect("warns");
    assert!(warning.starts_with("!! GLOBAL INSTRUCTIONS OUT OF DATE (unstamped): "), "{warning}");
    let hash = node(
        "const { sourceHash } = await import('./scripts/composed-claude.mjs'); print(sourceHash(input.base, input.overlay));",
        &json!({ "base": "rule one\n", "overlay": "mine\n" }),
    );
    assert_eq!(json!(notices::composed::source_hash("rule one\n", "mine\n")), hash);
    fixture.dir.write("home/.claude/CLAUDE.md", &format!("# composed\r\n<!-- source-hash: {} -->\r\n", hash.as_str().unwrap_or("")));
    assert_eq!(notices::composed::warning(&call), None);
}

#[test]
fn the_alerts_on_disk_are_shown() {
    let fixture = Fixture::new("lines-alerts");
    fixture.dir.write("home/.claude/data-sync/alert.txt", "2026-01-01T00:00:00Z push failed\n");
    let record = r#"{"sha":"abc1234","files":["a.test.mjs","b.test.mjs"],"state":"failed","failed":["a.test.mjs"],"pid":1}"#;
    fixture.dir.write("home/.claude/claude-kit-runtime/publish-followup.json", record);
    let call = fixture.call().build();
    assert_eq!(notices::alerts::data_sync(&call).as_deref(), Some("!! 2026-01-01T00:00:00Z push failed"));
    let line = notices::alerts::publish_follow_up(&call).expect("a line");
    let javascript = node(
        "const { followupLine } = await import('./scripts/publish-followup.mjs'); print(followupLine(input.root));",
        &json!({ "root": fixture.dir.path("home/.claude/claude-kit-runtime") }),
    );
    assert_eq!(json!(line), javascript);
}

#[test]
fn a_program_that_keeps_the_page_from_its_port_is_named_while_the_service_waits() {
    let fixture = Fixture::new("lines-page-port");
    let call = fixture.call().env("CLAUDE_HOME", &fixture.dir.path("home/.claude")).build();
    let note = |by: u32| json!({ "port": 4319, "program": "other.exe", "pid": 7, "why": "it is left alone", "by": by }).to_string();
    fixture.dir.write("home/.claude/claude-kit-web/page-wait.json", &note(std::process::id()));
    let line = "!! the kit's web page waits for port 4319, held by other.exe (process 7): it is left alone";
    assert_eq!(notices::alerts::page_wait(&call).as_deref(), Some(line));
    fixture.dir.write("home/.claude/claude-kit-web/page-wait.json", &note(u32::MAX - 3));
    assert_eq!(notices::alerts::page_wait(&call), None, "the service that waited is gone");
}

#[test]
fn the_main_thread_model_and_the_open_proposals_are_said() {
    let fixture = Fixture::new("lines-models");
    let table = "dispatch:\n  refresh_days: 9999\n  jobs:\n    coordination:\n      family: sonnet\n    plan:\n      family: opus\n      fallback: fable\n    implement:\n      family: opus\n";
    fixture.dir.write("kit/.ai/config.yml", table);
    let row = r#"{"ts":"2026-01-01T00:00:00Z","job":"implement","model":"sonnet","outcome":"completed"}"#;
    fixture.dir.write("repo/.ai/dispatch-outcomes.jsonl", &format!("{row}\n{row}\n{row}\n"));
    let start = json!({ "hook_event_name": "SessionStart", "session_id": "s1", "model": "claude-opus-5", "cwd": fixture.dir.path("repo") });
    let call = fixture.call_of(start).kit_root(&fixture.dir.path("kit")).build();
    let section = |facts| {
        let mut ctx = hook_orient::Ctx { root: fixture.dir.path("repo"), ..hook_orient::Ctx::new(&call, facts) };
        notices::models::section(&mut ctx);
        ctx.out.join("\n")
    };
    assert!(section(&common::NOW).starts_with("--- MODEL TABLE: not checked yet"));
    let text = section(&common::NOW);
    let heard = common::NOW.news("s1", common::now_ms()).join("\n");
    assert!(heard.starts_with("MODEL TABLE: ") && heard.contains("main thread runs opus"), "{heard}");
    assert!(text.contains("models: ") && text.contains(" (checked under a minute ago)"), "{text}");
    assert!(text.contains("!! main thread runs opus (claude-opus-5); coordination runs on sonnet (KIT-D098)"), "{text}");
    assert!(text.contains("(opus, fallback fable)"), "{text}");
    assert!(text.contains("!! dispatch: 1 open proposal(s) — implement: opus->sonnet (3 landed clean) — node scripts/dispatch-report.mjs"), "{text}");
}

#[test]
fn a_game_with_a_deck_block_is_told_its_device() {
    let fixture = Fixture::new("lines-deck");
    fixture.dir.write("repo/.ai/config.yml", "key: TS\ndeck:\n  name: A Game\n  bin: game\n  cargo: [-p, game]\n");
    fixture.dir.write("home/.claude/steamdeck.json", r#"{"host":"deck.local"}"#);
    fixture.dir.write("home/.claude/deck-deploy/alert.txt", "MAINTAINER ACTION: Deck unreachable\n");
    let call = fixture.call().build();
    let lines = notices::devices::lines(&call, &fixture.dir.path("repo"));
    assert!(lines[1].starts_with("  Steam Deck deck@deck.local: node "), "{lines:?}");
    assert!(lines[1].contains("ssh -i ~/.ssh/steamdeck deck@deck.local 'tail -n 50 ~/Games/repo/last-run.log'"), "{lines:?}");
    assert_eq!(lines[2], "  MAINTAINER ACTION: Deck unreachable (tell the maintainer now; never wait on the device)");
}

#[test]
fn the_cost_line_counts_the_files_the_harness_inlines() {
    let fixture = Fixture::new("lines-cost");
    fixture.dir.write("home/.claude/CLAUDE.md", &"g".repeat(400));
    fixture.dir.write("repo/CLAUDE.md", &"p".repeat(41));
    fixture.dir.write("kit/skills/one/SKILL.md", "---\ndescription: does a thing\n---\n");
    fixture.dir.write("kit/agents/two.md", "---\ndescription: does another\n---\n");
    let call = fixture.call().kit_root(&fixture.dir.path("kit")).build();
    let orient = "o".repeat(80);
    let line_at = |now_ms: i64| {
        let mut call = call.clone();
        call.clock.now_ms = now_ms;
        cost::line(&hook_orient::Ctx { root: fixture.dir.path("repo"), ..hook_orient::Ctx::new(&call, &common::NOW) }, &orient)
    };
    let started = call.clock.now_ms;
    assert!(line_at(started).contains("the skill and agent list not counted yet"));
    let line = line_at(started);
    let javascript = node(
        "const { contextLine, estimateTokens } = await import('./scripts/context-budget.mjs'); print(contextLine({ orientTokens: estimateTokens(input.orient), root: input.root, home: input.home, kit: input.kit }));",
        &json!({ "orient": orient, "root": fixture.dir.path("repo"), "home": fixture.dir.path("home"), "kit": fixture.dir.path("kit") }),
    );
    assert_eq!(json!(line), javascript);

    // The descriptions are kept in one file, and a changed source is read again.
    let kept = kit_base::stat_cache::cache_dir(&call.env, &call.kit_root);
    assert_eq!(std::fs::read_dir(&kept).expect("made").count(), 1);
    fixture.dir.write("kit/agents/two.md", &format!("---\ndescription: {}\n---\n", "longer ".repeat(40)));
    let later = started + 60 * 60_000;
    assert_eq!(line_at(later), line, "the last count stands while the next one runs");
    assert_ne!(line_at(later), line);
}

/// Two programs, one after the other.
#[test]
fn what_a_game_does_beside_its_framework_is_listed_once_it_is_known() {
    let fixture = Fixture::new("lines-concerns");
    fixture.git(&["init", "-q"]);
    fixture.dir.write("kit/frameworks/fw.md", "---\nname: fw\ntitle: fw\ndetect:\n  submodule: fw\n  paths:\n    - fw/rust\n---\nbody\n");
    let script = "export const concernBlock = async (root) => ['--- FRAMEWORK OWNS THIS: moved ---', `  noise in ${root.split(/[\\\\/]/).pop()}`];\n";
    fixture.dir.write("kit/scripts/concern-check.mjs", script);
    let section = |facts| {
        let call = fixture.call().kit_root(&fixture.dir.path("kit")).build();
        let mut ctx = hook_orient::Ctx::new(&call, facts);
        concerns::section(&mut ctx);
        ctx.out
    };
    assert_eq!(section(&common::NEVER), Vec::<String>::new(), "a project with no framework");
    fixture.dir.write("repo/fw/rust/.keep", "");
    assert!(section(&common::NOW)[0].starts_with("--- FRAMEWORK OWNS THIS: not checked yet"));
    assert_eq!(section(&common::NOW), ["--- FRAMEWORK OWNS THIS: moved (checked under a minute ago) ---", "  noise in repo", ""]);
}

#[test]
fn a_start_with_no_home_folder_writes_no_registry_and_says_so() {
    let fixture = Fixture::new("lines-homeless");
    fixture.git(&["init", "-q"]);
    let call = fixture.call().env("HOME", "").env("USERPROFILE", "").build();
    let mut ctx = hook_orient::Ctx::new(&call, &common::NEVER);
    hook_orient::worktree::section(&mut ctx);
    let text = ctx.top.join("\n");
    assert!(text.contains("!! PROJECT NOT RECORDED: no home folder is set"), "{text}");
    for base in [env!("CARGO_MANIFEST_DIR").to_string(), fixture.dir.path("repo")] {
        assert!(!std::path::Path::new(&base).join(".claude/claude-kit-projects.json").exists(), "{base} got a registry");
    }
}

#[test]
fn the_cost_line_gives_the_last_sessions_whole_first_request() {
    let fixture = Fixture::new("lines-whole");
    let call = fixture.call().build();
    let root = fixture.dir.path("repo");
    let encoded = root.replace([':', '\\', '/', ' '], "-");
    let usage = |input: u32| json!({ "type": "assistant", "message": { "usage": { "input_tokens": input, "cache_creation_input_tokens": 100, "cache_read_input_tokens": 20 } } });
    let put = |name: &str, text: String| fixture.dir.write(&format!("home/.claude/projects/{encoded}/{name}.jsonl"), &text);
    put("s0", format!("{{\"type\":\"user\"}}\n{}\n{}\n", usage(3), usage(9000)));
    put("s1", format!("{}\n", usage(7000)));
    let ctx = hook_orient::Ctx { root, ..hook_orient::Ctx::new(&call, &common::NEVER) };
    let line = cost::line(&ctx, "text");
    assert!(line.ends_with("; whole first request of the last session 123"), "its own transcript s1 is not it: {line}");
}

#[test]
fn the_search_forms_are_left_when_the_start_is_cut_to_headers() {
    let fixture = Fixture::new("lines-search-forms");
    let call = fixture.call().build();
    let mut ctx = hook_orient::Ctx::new(&call, &common::NEVER);
    notices::header(&mut ctx);
    let (cut, was_cut) = hook_orient::budget::fit(&ctx.out.join("\n"), 0, "");
    assert!(was_cut, "{cut}");
    for form in ["q code <text> [--path <dir>]", "q sym <name>", "q file <glob>", "q show <id>"] {
        assert!(cut.contains(form), "{form}: {cut}");
    }
}

#[test]
fn the_read_and_write_rule_names_the_command_for_ended_runs() {
    let fixture = Fixture::new("lines-ended-runs");
    let call = fixture.call().build();
    let mut ctx = hook_orient::Ctx::new(&call, &common::NEVER);
    notices::header(&mut ctx);
    let at = ctx.out.iter().position(|line| line.starts_with("--- READ AND WRITE")).expect("the rule");
    assert!(ctx.out[at + 1].contains("builds --ended [N]"), "{:?}", &ctx.out[at..]);
}
