//! Each check refuses one call and lets one pass, and every answer is the JavaScript hook's.

mod world;

use hook_parity::Side;
use serde_json::json;
use world::cases::{call, case, check, with, Prepare, CLEAN};
use world::{at, git_in, iso_now, ladder, now_ms};

#[test]
fn the_model_and_job_checks() {
    let inherited = json!({ "subagent_type": "general-purpose", "description": "do it", "prompt": CLEAN });
    check(vec![
        case("inherited fable", inherited.clone(), &["dispatch-ladder", "would run on fable"], &[])
            .on(|side| side.write("fable.jsonl", "{\"type\":\"assistant\",\"message\":{\"model\":\"claude-fable-5-1\"}}\n"))
            .payload(json!({ "transcript_path": "%DIR%/fable.jsonl" })),
        case("no model to name", inherited, &["cannot be labelled"], &["would run on fable"]),
        case("a named model", call(CLEAN), &[], &["dispatch-ladder", "dispatch-job", "brief-decisions", "shared-tree-dispatch"]),
        case("no job", call("fix the lap counter."), &["dispatch-job"], &[]),
        case("escalation", call("[job: ui-creative] fix KIT-T9002, the lap counter."), &["dispatch-escalation"], &[]),
        case("reasoned escalation", call("[job: ui-creative] [escalate: five crates] fix KIT-T9002."), &[], &["dispatch-escalation"]),
        case("stale table", call(CLEAN), &["capability-table-stale"], &[]).on(|side| ladder(side, "2000-01-01")),
    ]);
}

#[test]
fn the_difficulty_check() {
    let stamped = |name: &'static str, prompt: &str, says: &'static [&'static str], not: &'static [&'static str]| {
        case(name, call(prompt), says, not)
            .on(|side| side.write("late.jsonl", "{\"timestamp\":\"2999-01-01T00:00:00Z\"}\n"))
            .payload(json!({ "transcript_path": "%DIR%/late.jsonl" }))
    };
    check(vec![
        stamped("no assessment", "[job: build] fix the lap counter.", &["dispatch-difficulty"], &[]),
    ]);
    let sonnet = with(with(call(CLEAN), "model", json!("sonnet")), "description", json!("[Sonnet 5.6] do it"));
    check(vec![case("assessed", sonnet, &[], &["dispatch-difficulty", "dispatch-job"])
        .on(|side| side.write("late.jsonl", "{\"timestamp\":\"2999-01-01T00:00:00Z\"}\n"))
        .payload(json!({ "transcript_path": "%DIR%/late.jsonl" }))]);
}

#[test]
fn the_brief_checks() {
    let writer = |name: &'static str, prompt: &str, says: &'static [&'static str], not: &'static [&'static str]| {
        case(name, call(&format!("[prior-work-checked: none] {prompt}")), says, not)
    };
    check(vec![
        writer("lessons", "[job: build] improve the streaming of terrain chunks and the render pass in rg-meshkit.", &["lessons-checked", "conformance-named"], &[]),
        writer("cited lessons", "[job: build] [lessons-checked: L-R01] [conformance: not affected: docs only] improve the render pass.", &[], &["lessons-checked", "conformance-named"]),
        writer("ui", "[job: build] give the settings menu a bigger font size and more padding.", &["ui-framework-first"], &[]),
        writer("seeds", "[job: build] add a rock generator and critique the meshes.", &["seeds-for-critique"], &[]),
        writer("14 seeds", "[job: build] add a rock generator and show 14 seeds of it for critique.", &[], &["seeds-for-critique"]),
        writer("background run", "[job: build] start cargo run in the background and watch it.", &["background-run"], &[]),
        writer("path restore", "[job: build] then run git checkout 1a2b3c4d -- src/ to put it back.", &["path-restore"], &[]),
        writer("whole suite", "[job: build] run cargo test --workspace before the commit.", &["tests-not-implicit"], &[]),
        writer("signed suite", "[job: build] [tests-signoff: \"run it all\"] run cargo test --workspace.", &[], &["tests-not-implicit"]),
        writer("ungrounded feature", "[job: build] implements KIT-T9001: add the second track.", &["brief-grounded"], &[]),
        writer("grounded feature", "[job: build] implements KIT-T9001 [maintainer-words: \"add jumps\"] [reuses: the track builder] add it.", &[], &["brief-grounded"]),
        writer("design", "[job: plan] design the replay file: its storage model and the file of each replay.", &["rulings-checked", "brief-decisions", "framework-checked"], &[]),
        writer("cited design", "[job: plan] [rulings-checked: q inbox] [framework-checked: rg-meshkit] design per KIT-D010 the replay file.", &[], &["rulings-checked", "framework-checked"]),
        case("reader ordered to run", with(call("[job: plan] [rulings-checked: none] run cargo test -p lap."), "subagent_type", json!("claude-kit:researcher")), &["readonly-orders"], &[]),
        case("reader reads", with(call("[job: plan] [rulings-checked: none] read the lap counter."), "subagent_type", json!("claude-kit:researcher")), &[], &["readonly-orders"]),
    ]);
}

#[test]
fn the_earlier_work_check() {
    let build = "[job: build] fix the lap counter.";
    check(vec![
        case("untracked source", call(build), &["prior-work-checked"], &[]).on(|side| side.write("repo/src/laps.rs", "fn laps() {}\n")),
        case("nothing left over", call(build), &[], &["prior-work-checked"]),
    ]);
}

/// The project declares the ground's look fixed by one decision.
fn ground_look(side: &Side) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\nfixed_looks:\n  # the ground\n  - KIT-D010: src/ground, src/roads.rs   # stepped\nother: 1\n");
}

#[test]
fn the_fixed_look_check() {
    let brief = |paths: &str| call(&format!("{CLEAN} [paths: {paths}]"));
    let refused: &[&str] = &["fixed-look", "KIT-D010", "src/roads.rs"];
    check(vec![
        case("a declared file", brief("src/a.rs, src/roads.rs"), refused, &[]).on(ground_look),
        case("a file in a declared folder", brief("src/ground/hill.rs"), &["fixed-look"], &[]).on(ground_look),
        case("a folder that holds one", brief("src"), &["fixed-look"], &[]).on(ground_look),
        case("a longer id", with(brief("src/roads.rs"), "prompt", json!(format!("{CLEAN} [paths: src/roads.rs] KIT-D0101"))), &["fixed-look"], &[]).on(ground_look),
        case("the ruling named", with(brief("src/roads.rs"), "prompt", json!(format!("{CLEAN} [paths: src/roads.rs] The stepped ground stays (KIT-D010)."))), &[], &["fixed-look"]).on(ground_look),
        case("other files", brief("src/a.rs, src/ground_test.rs"), &[], &["fixed-look"]).on(ground_look),
        case("unknown files", brief("*"), &[], &["fixed-look"]).on(ground_look),
        case("no paths", call(CLEAN), &[], &["fixed-look"]).on(ground_look),
        case("a reader", call(&format!("{CLEAN} [read-only: a survey] [paths: src/roads.rs]")), &[], &["fixed-look"]).on(ground_look),
        case("nothing declared", brief("src/roads.rs"), &[], &["fixed-look"]),
    ]);
}

fn second_writer(side: &Side) {
    let row = json!({ "id": "aaaa1111", "status": "in-flight", "scope": "general-purpose", "task": "laps", "firstSeen": iso_now(), "ts": iso_now(), "paths": ["src/a.rs"] });
    side.write("repo/.ai/agents.jsonl", &format!("{row}\n"));
}

#[test]
fn the_shared_tree_check() {
    check(vec![
        case("no paths", call(CLEAN), &["shared-tree-dispatch", "KIT-T1510"], &[]).on(second_writer),
        case("overlapping", call(&format!("{CLEAN} [paths: src/a.rs]")), &["shared-tree-dispatch"], &[]).on(second_writer),
        case("apart", call(&format!("{CLEAN} [paths: src/b.rs] Leave it compiling.")), &[], &["shared-tree-dispatch", "KIT-T1510"]).on(second_writer),
    ]);
}

#[test]
fn the_tree_checks() {
    let other: Prepare = |side| {
        side.write("other/.ai/config.yml", "ids:\n  key: \"OTH\"\n");
        git_in(&side.env, &at(side, "other"), &["init", "-q", "-b", "main"]);
        side.write("registry.json", &json!({ "projects": { "other": at(side, "other") } }).to_string());
    };
    check(vec![
        case("another project's tree", call(&format!("{CLEAN} [tree: %DIR%/other]")), &["tree-project-dispatch"], &[]).on(other),
        case("its ticket cited", call(&format!("{CLEAN} [tree: %DIR%/other] OTH-T1")), &[], &["tree-project-dispatch"]).on(other),
        case("isolation", with(call(CLEAN), "isolation", json!("worktree")), &["cold-worktree-build"], &[]),
        case("asked for", with(call(&format!("{CLEAN} [maintainer-asked-worktree: yes, one]")), "isolation", json!("worktree")), &[], &["cold-worktree-build"]),
        case("a named worktree", call(&format!("{CLEAN} Work in {}.", pointer("wt", "worktrees"))), &["cold-worktree-build"], &[]),
        case("a named submodule", call(&format!("{CLEAN} Work in {}.", pointer("sub", "modules"))), &[], &["cold-worktree-build"]),
    ]);
}

/// A folder whose `.git` file points into `kind`, at a path without spaces: a brief's path ends at the first one.
fn pointer(name: &str, kind: &str) -> String {
    let dir = format!("{}/{name}", env!("CARGO_TARGET_TMPDIR").replace('\\', "/"));
    std::fs::create_dir_all(&dir).expect("folder");
    std::fs::write(format!("{dir}/.git"), format!("gitdir: /r/.git/{kind}/{name}\n")).expect("pointer");
    dir
}

/// Another session holds `src/a.rs`, changed and not committed.
fn held(side: &Side) {
    use kit_store::checkout_holder::{holders_dir, Beat, Claim, Holders};
    use kit_store::frameworks::turn_writes::record_turn_write;
    side.write("repo/src/a.rs", "one\n");
    git_in(&side.env, &side.repo, &["add", "src/a.rs"]);
    git_in(&side.env, &side.repo, &["commit", "-qm", "a"]);
    let head = kit_base::repo_fs::head_commit(&side.repo);
    side.write("repo/src/a.rs", "two\n");
    let tree = kit_base::paths::git_root(&side.repo, &side.env);
    let turns = kit_store::turn_state::TurnStore { dir: kit_store::turn_state::state_dir(&side.env, None), uid: None, dry_run: false };
    record_turn_write(&turns, &tree, &format!("{tree}/src/a.rs"), "other", now_ms(), &side.env);
    let holders = Holders { dir: holders_dir(&side.env) };
    holders.beat(&Beat { tree: &tree, session: "other", label: "w", origin: &tree, now_ms: now_ms(), ..Beat::default() });
    holders.claim_file(&Claim { tree: &tree, session: "other", agent: "w", label: "w", rel: "src/a.rs", head: &head, now_ms: now_ms() });
}

#[test]
fn the_checkout_holder_check() {
    check(vec![
        case("a held file", call(&format!("{CLEAN} [paths: src/a.rs]")), &["checkout-holder"], &[]).on(held),
        case("another file", call(&format!("{CLEAN} [paths: src/b.rs]")), &[], &["checkout-holder"]).on(held),
    ]);
}

/// A brokered checkout; with `live`, its daemon is this test's process.
fn brokered(side: &Side, live: bool) {
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\nbroker:\n  repos:\n    - name: root\n      path: .\n");
    if live {
        let config = kit_broker::config::read_broker_config(&side.repo, None, &side.env).expect("a broker config");
        let lock = kit_broker::config::broker_paths(&config).lock;
        std::fs::create_dir_all(jspath_dirname(&lock)).expect("folder");
        let held = json!({ "pid": std::process::id(), "host": kit_broker::lock::hostname() });
        std::fs::write(lock, held.to_string()).expect("lock");
    }
}

fn jspath_dirname(path: &str) -> String {
    kit_base::jspath::dirname(kit_base::jspath::Style::native(), path)
}

fn worker_in_flight(side: &Side) {
    brokered(side, false);
    let row = json!({ "id": "bbbb2222", "status": "in-flight", "scope": "claude-kit:patch-worker", "task": "laps", "firstSeen": iso_now(), "ts": iso_now(), "paths": ["src/a.rs"] });
    side.write("repo/.ai/agents.jsonl", &format!("{row}\n"));
}

#[test]
fn the_broker_checks() {
    let worker = |prompt: &str| with(call(prompt), "subagent_type", json!("claude-kit:patch-worker"));
    check(vec![
        case("a live daemon", call(CLEAN), &["broker-owned-tree"], &[]).on(|side| brokered(side, true)),
        case("no daemon", call(CLEAN), &[], &["broker-owned-tree"]).on(|side| brokered(side, false)),
        case("worker without paths", worker(CLEAN), &["patch-worker-discipline"], &[]).on(|side| brokered(side, false)),
        case("worker with paths", worker(&format!("{CLEAN} [paths: src/b.rs]")), &["Train rules for"], &["patch-worker-discipline"]).on(worker_in_flight),
        case("worker behind another", worker(&format!("{CLEAN} [paths: src/a.rs]")), &["patch-worker-discipline", "QUEUED q-bbbb2222-none behind"], &[])
            .on(worker_in_flight),
    ]);
}

/// A finished agent of KIT-T9002 whose context is one command's output; `handoff` writes its block in the ticket.
fn wasteful(side: &Side, handoff: bool) {
    let rows = [
        json!({ "type": "user", "message": { "content": "brief" } }),
        json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use", "id": "1", "name": "Bash", "input": { "command": "cargo test" } }] } }),
        json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "1", "content": "word ".repeat(40_000) }] } }),
    ];
    // Agent output is read under the Claude folders and the `claude*` temp folders only.
    side.write("tmp/claude/waste.jsonl", &rows.map(|r| r.to_string()).join("\n"));
    let row = json!({ "id": "cccc3333", "status": "completed", "scope": "general-purpose", "tickets": ["KIT-T9002"], "ts": iso_now(),
        "targetRoot": kit_base::paths::git_root(&side.repo, &side.env), "transcript": at(side, "tmp/claude/waste.jsonl") });
    side.write("repo/.ai/agents.jsonl", &format!("{row}\n"));
    if handoff {
        side.write(
            "repo/.ai/tickets/KIT-T9002-lap-counter.md",
            "---\nid: KIT-T9002\ntype: bug\ntitle: Laps\nstatus: doing\n---\n\n## Notes\nHandoff cccc3333\nJobs: none\nState: x\nNext: y\nFiles: z\n",
        );
    }
}

#[test]
fn the_handoff_check_and_the_waste_warning() {
    let replace = format!("{CLEAN} [maintainer-asked-parallel: yes] KIT-T9002");
    check(vec![
        case("no handoff", call(&replace), &["handoff-before-replace"], &[]).on(|side| wasteful(side, false)),
        case("handed off", call(&replace), &["avoidable output (KIT-D149)"], &["handoff-before-replace"]).on(|side| wasteful(side, true)),
    ]);
}

#[test]
fn the_brief_warnings() {
    let says = |name: &'static str, words: &str, markers: &'static [&'static str]| case(name, call(&format!("{CLEAN} {words}")), markers, &[]);
    let quiet = |name: &'static str, words: &str, markers: &'static [&'static str]| case(name, call(&format!("{CLEAN} {words}")), &[], markers);
    check(vec![
        says("superseded", "Follow KIT-D009.", &["Check id: dispatch-superseded"]),
        quiet("replacement recorded", "KIT-D011 supersedes KIT-D009.", &["Check id: dispatch-superseded"]),
        says("game run", "Then do a launch check.", &["(KIT-T1492)"]),
        quiet("game run forbidden", "Never do a launch check.", &["(KIT-T1492)"]),
        says("no stop", "Measure the frame time.", &["KIT-T2170): this"]),
        quiet("a stop", "Measure the frame time, at most 3 runs. Then a push sweep.", &["KIT-T2170): this"]),
        says("writer env", "Export KIT_BUILD_WRITER first.", &["reads CLAUDE_KIT_BUILD_WRITER only"]),
        quiet("right env", "Export CLAUDE_KIT_BUILD_WRITER first.", &["reads CLAUDE_KIT_BUILD_WRITER only"]),
        says("owed edit", "That file belongs to another session: draft the rows for it.", &["(KIT-T2192). File"]),
        quiet("own file", "The file is yours: draft the rows.", &["(KIT-T2192). File"]),
    ]);
}

#[test]
fn the_new_agent_warning() {
    let prepare: Prepare = |side| {
        side.write("ladder/agents/late.md", "---\nname: late\n---\n");
        side.write("old.jsonl", "{\"timestamp\":\"2000-01-01T00:00:00Z\"}\n");
        side.write("new.jsonl", "{\"timestamp\":\"2999-01-01T00:00:00Z\"}\n");
        let kit = at(side, "ladder");
        git_in(&side.env, &kit, &["init", "-q", "-b", "main"]);
        git_in(&side.env, &kit, &["add", "-A"]);
        git_in(&side.env, &kit, &["commit", "-qm", "agents"]);
    };
    let late = with(call(&format!("{CLEAN} [allow-fable: x]")), "subagent_type", json!("claude-kit:late"));
    check(vec![
        case("added since the start", late.clone(), &["agent-registry-stale", "(KIT-T431)."], &[])
            .on(prepare)
            .payload(json!({ "transcript_path": "%DIR%/old.jsonl" })),
        case("there at the start", late, &[], &["agent-registry-stale"]).on(prepare).payload(json!({ "transcript_path": "%DIR%/new.jsonl" })),
    ]);
}
