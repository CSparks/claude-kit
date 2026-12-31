//! The cases of hooks/claims-release-verb.test.mjs and hook-entry-run.test.mjs, run through the JavaScript and the port
//! in one throwaway repo. The JavaScript reads the wiring of its day in `hooks/legacy/hooks.json`. No command here is run.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use hook_claims_release_gate::CHECK;
use hook_core::{Call, Payload};
use kit_base::Clock;
use hook_parity::{js_hook, kit_root, run_rust, Outcome, Side};
use serde_json::{json, Value};

const SUB: &str = "subAgent1";

fn node(side: &Side, args: &[&str], input: &str) -> Outcome {
    let mut child = Command::new("node")
        .args(args)
        .current_dir(&side.repo)
        .env_clear()
        .envs(side.env.iter())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node");
    child.stdin.take().expect("stdin").write_all(input.as_bytes()).expect("payload");
    let done = child.wait_with_output().expect("hook");
    Outcome {
        status: done.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&done.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&done.stderr).into_owned(),
    }
}

fn payload(side: &Side, agent: &str, tool: &str, command: &str) -> Value {
    let mut payload = json!({ "session_id": "parity", "cwd": side.repo, "hook_event_name": "PreToolUse",
        "tool_name": tool, "tool_input": { "command": command } });
    if !agent.is_empty() {
        payload["agent_id"] = json!(agent);
    }
    payload
}

fn both(side: &Side, agent: &str, tool: &str, command: &str) -> [Outcome; 2] {
    let payload = payload(side, agent, tool, command);
    [node(side, &[&js_hook("claims-release-gate")], &payload.to_string()), run_rust(CHECK, &payload, side)]
}

/// The refusal without the one line only the port adds, on how a note words it.
fn without_wording(refusal: &str) -> String {
    refusal.split_inclusive('\n').filter(|line| !line.contains("word it differently")).collect()
}

/// Both give `status` and the same words.
fn agree(side: &Side, status: i32, cases: &[&str]) -> Vec<String> {
    cases
        .iter()
        .filter_map(|command| {
            let [js, mut rust] = both(side, SUB, "Bash", command);
            rust.stderr = without_wording(&rust.stderr);
            (js.status != status || rust.status != status || js.stderr != rust.stderr || js.stdout != rust.stdout).then(|| {
                format!("{command:?}: expected {status}, javascript {} / rust {}\n--- js\n{}\n--- rust\n{}", js.status, rust.status, js.stderr, rust.stderr)
            })
        })
        .collect()
}

fn check(failed: Vec<String>) {
    assert!(failed.is_empty(), "{} failing case(s):\n{}", failed.len(), failed.join("\n"));
}

#[test]
fn a_release_is_judged_as_the_hook_judges_it() {
    let side = Side::new("claims");
    let script = format!("{}/scripts/claims.mjs", kit_root().replace('\\', "/"));
    let quoted = format!("node \"{script}\" --release a55dead0 --reason x");
    let backslashed = format!("node {} --release a55dead0 --reason x", script.replace('/', "\\"));
    let imported = format!("node -e \"import('{script}').then((m) => m.releaseDead({{ id: 'a55dead0', reason: 'x' }}))\"");
    let variable = format!("S={script}; node \"$S\" --release a55dead0 --reason x");
    let mut failed = agree(
        &side,
        2,
        &[
            "claims --release a37b9acc2334bdbcb --reason \"x\"",
            "node scripts/claims.mjs --release abc --reason x",
            &quoted,
            "'claims' '--release' a55dead0 --reason x",
            "cla\"\"ims --release a55dead0 --reason x",
            &backslashed,
            "bash -c \"claims --release a55dead0 --reason x\"",
            "sh -c 'cl\\aims --release a55dead0 --reason x'",
            "eval \"claims --release a55dead0 --reason x\"",
            "powershell -Command \"& claims --release a55dead0 --reason x\"",
            &imported,
            &variable,
            "R=--release; claims $R a55dead0 --reason x",
            "builds --run \"claims --release a55dead0 --reason x\"",
            "echo $(claims --release a55dead0 --reason x)",
            "echo \"claims --release a55dead0 --reason x\" | bash",
            "node -e \"import('hooks/lib/checkout-holder.mjs').then((m) => m.releaseAgent('a55dead0'))\"",
            "ls /tmp/claude-kit-turnstate/claims-stamps",
            "q code releaseAgent; ls /tmp/claude-kit-turnstate/claims-stamps",
            "claims --release a55dead0 --reason \"it's",
            "sudo claims --release a55dead0 --reason x",
            "env X=1 claims --release a55dead0 --reason x",
            "echo \"$(claims --release a55dead0 --reason x)\" done",
            "echo \"`claims --release a55dead0 --reason x`\"",
            "q code \"releaseAgent\" | bash",
            "echo \"releaseAgent('a55dead0')\" | node",
            "cd /d/kit; echo \"m.releaseAgent('a55dead0')\" > x.mjs; cd /d",
            "q code releaseAgent; node -e \"import('./x.mjs').then((m) => m.releaseAgent('a55dead0'))\"",
            "cd /d/kit; q code \"$(node -e 'releaseAgent()')\"",
            "q code releaseAgent | xargs node",
            "q code releaseAgent | tee x.mjs",
        ],
    );
    failed.extend(agree(
        &side,
        0,
        &[
            "echo claims",
            "git status",
            "q code \"claims --release\"",
            "cd /d/dev/claude-kit; q code 'export function releaseAgent|releaseDead' --regex --path hooks/lib -A 8 2>&1 | cut -c1-170 | head -40",
            "cd /d/dev/claude-kit && q sym releaseAgent 2>/dev/null; q file 'hooks/lib/claims-stamps*' | wc -l",
            "t notes KIT-T1288 'claims --release is main thread only'",
            "cat hooks/lib/agent-claims.mjs",
            "node hooks/claims-release-verb.test.mjs",
            "cargo build --release",
            "node scripts/claims.mjs",
            "git commit -m \"claims --release is main-thread only\"",
            "git commit -m 'claims --release is main-thread only'",
            "cd /d/kit && git commit -q -m 'claims --release is (main-thread) only' -- hooks/lib/a.mjs",
            "cargo test -p rg-claims --release",
        ],
    ));
    check(failed);
}

#[test]
fn the_main_thread_is_stamped_as_the_hook_stamps_it() {
    let side = Side::new("stamp");
    let nonce = |text: &str| -> String {
        let after = text.split("CLAUDE_KIT_CLAIMS_STAMP").nth(1).unwrap_or("");
        after.chars().skip_while(|c| !c.is_ascii_hexdigit()).take_while(char::is_ascii_hexdigit).collect()
    };
    for tool in ["Bash", "PowerShell"] {
        let ask = "claims --release a55dead0 --reason \"x\"";
        let [js, rust] = both(&side, "", tool, ask);
        let (first, second) = (nonce(&js.stdout), nonce(&rust.stdout));
        assert_eq!((first.len(), second.len()), (32, 32), "{tool}: {} / {}", js.stdout, rust.stdout);
        let masked = |text: &str, n: &str| serde_json::from_str::<Value>(&text.replace(n, "N")).expect("json");
        assert_eq!(masked(&js.stdout, &first), masked(&rust.stdout, &second), "{tool}");

        // The stamp the port wrote is the one scripts/claims.mjs consumes, once.
        let consume = format!(
            "import('file:///{}').then((m) => console.log(m.consumeStamp('{second}', 'a55dead0'), m.consumeStamp('{second}', 'a55dead0')))",
            format!("{}/hooks/lib/claims-stamp.mjs", kit_root().replace('\\', "/")).trim_start_matches('/')
        );
        let read = node(&side, &["--input-type=module", "-e", &consume], "");
        assert_eq!(read.stdout.trim(), "true false", "{}", read.stderr);
    }
    for command in ["claims --list", "cargo test --release claims 123", "cargo test --test claims --release -p rg-claims", "echo claims", "git status"] {
        let [js, rust] = both(&side, "", "Bash", command);
        assert_eq!((js.status, js.stdout.as_str()), (0, ""), "{command}");
        assert_eq!((rust.status, rust.stdout.as_str()), (0, ""), "{command}");
    }
}

/// Who the script finds on record for `files`, asked twice.
fn taken(side: &Side, files: &str) -> String {
    let module = format!("{}/hooks/lib/claims-stamp.mjs", kit_root().replace('\\', "/"));
    let read = format!(
        "import('file:///{}').then((m) => {{ const ask = () => m.takeDoneCall({{ files: {files}, cwd: process.cwd() }})?.agent ?? 'none'; console.log(ask(), ask()); }})",
        module.trim_start_matches('/')
    );
    let answer = node(side, &["--input-type=module", "-e", &read], "");
    assert_eq!(answer.status, 0, "{}", answer.stderr);
    answer.stdout.trim().to_string()
}

/// A plain `--done` passes as written, and the script reads its caller from the record, once (KIT-T2567).
#[test]
fn a_plain_done_call_is_left_as_written_and_recorded() {
    let side = Side::new("done");
    for (tool, command) in [("Bash", "claims --done src/a.rs"), ("Bash", "claims --done \"src/a.rs\""), ("PowerShell", "claims --done src\\a.rs")] {
        let payload = payload(&side, "a1b2c3d4e5f6a7b8c", tool, command);
        let rust = run_rust(CHECK, &payload, &side);
        assert_eq!((rust.status, rust.stdout.as_str()), (0, ""), "{command}: {}", rust.stderr);
        if tool == "Bash" || cfg!(windows) {
            assert_eq!(taken(&side, "['src/a.rs']"), "a1b2c3d4e5f6a7b8c none", "{command}");
        }
        let js = node(&side, &[&js_hook("claims-release-gate")], &payload.to_string());
        assert_eq!((js.status, js.stdout.as_str()), (0, ""), "{command}: {}", js.stderr);
        assert_eq!(taken(&side, "['src/a.rs']").split(' ').nth(1), Some("none"), "{command}");
    }
}

#[test]
fn a_done_call_written_any_other_way_is_refused_and_leaves_no_record() {
    let side = Side::new("done-other");
    check(agree(
        &side,
        2,
        &[
            "claims --done src/a.rs; claims --release a55dead0 --reason x",
            "claims --done src/a.rs && git status",
            "cd src && claims --done a.rs",
            "claims --done $F",
            "claims --done src/a.rs --release a55dead0",
            "claims --done",
            "bash -c \"claims --done src/a.rs\"",
            "D=--done; claims $D src/a.rs",
            "echo \"claims --done src/a.rs\" | bash",
            "export CLAUDE_KIT_CLAIMS_STAMP='00000000000000000000000000000000'; claims --done src/a.rs",
        ],
    ));
    // Nor may a subagent write or spend a record itself.
    check(agree(
        &side,
        2,
        &[
            "node -e \"import('./hooks/lib/claims-stamp.mjs').then((m) => m.recordDoneCall({ files: ['src/a.rs'] }))\"",
            "node -e \"import('./hooks/lib/claims-stamp.mjs').then((m) => m.takeDoneCall({ files: ['src/a.rs'] }))\"",
        ],
    ));
    let [js, rust] = both(&side, "", "Bash", "cd src && claims --done a.rs");
    assert_eq!((js.status, rust.status), (2, 2), "the main thread too");
    assert_eq!(taken(&side, "['src/a.rs']"), "none none");
}

#[test]
fn records_of_two_writers_for_one_file_release_neither_and_a_refused_call_leaves_none() {
    let side = Side::new("done-two");
    for agent in ["aaaa1111bbbb2222c", "dddd3333eeee4444f"] {
        assert_eq!(run_rust(CHECK, &payload(&side, agent, "Bash", "claims --done src/a.rs"), &side).status, 0);
    }
    assert_eq!(taken(&side, "['src/a.rs']"), "none none");
    let payload = payload(&side, "aaaa1111bbbb2222c", "Bash", "claims --done src/a.rs");
    let call = Call {
        payload: Payload::from_value(payload).expect("an event"),
        env: side.env.clone(),
        clock: Clock::system(),
        cwd: side.repo.clone(),
        command_dir: String::new(),
        kit_root: kit_root(),
        deadline: Instant::now() + Duration::from_secs(60),
    };
    assert!(CHECK.run(&call).expect("verdict").refusal.is_none());
    CHECK.call_refused(&call);
    assert_eq!(taken(&side, "['src/a.rs']"), "none none");
}

#[test]
fn a_hook_run_is_judged_as_the_hook_judges_it() {
    let side = Side::new("entry");
    let mut failed = agree(
        &side,
        2,
        &[
            "echo '{\"tool_name\":\"TaskStop\"}' | node hooks/agent-roster.mjs",
            "node \"C:/Users/x/.claude/claude-kit-runtime/current/hooks/compat-run.mjs\" agent-roster.mjs < p.json",
            "CLAUDE_PLUGIN_ROOT=x node hooks/compat-run.mjs agent-roster.mjs < p.json",
            "node D:\\kit\\hooks\\dispatch-guard.mjs < p.json",
            "node.exe hooks/flush.mjs < p.json",
            "node hooks/commit-gate.mjs < p.json",
            "node hooks/shell-checks.mjs < p.json",
            "node hooks/agent-r\\oster.mjs < p.json",
            "bash -c \"node hooks/agent-roster.mjs < p.json\"",
            "builds --run \"node hooks/flush.mjs\"",
            "node -e \"import('./hooks/agent-roster.mjs')\"",
            "node --import ./hooks/agent-roster.mjs x.mjs",
            "./hooks/agent-roster.mjs < p.json",
            "cd D:/dev/kit && node hooks/agent-roster.mjs < p.json",
            "node hooks/code-graph.mjs < p.json",
            "cd hooks && node agent-roster.mjs < p.json",
            "node hooks/dispatch-guard.mjs",
            "node --check hooks/dispatch-guard.mjs && node hooks/dispatch-guard.mjs",
            "echo x | node --check hooks/dispatch-guard.mjs",
            "node --check hooks/dispatch-guard.mjs < p.json",
            "node --check hooks/dispatch-guard.mjs hooks/flush.mjs",
            "CLAUDE_PLUGIN_ROOT=x node --check hooks/dispatch-guard.mjs",
            "node --check --import ./hooks/agent-roster.mjs hooks/dispatch-guard.mjs",
            "node --check -e \"import('./hooks/dispatch-guard.mjs')\"",
            "node -c hooks/dispatch-guard.mjs",
            "bash -c \"node --check hooks/dispatch-guard.mjs\"",
            "t notes KIT-T1 \"a note\" | node hooks/agent-roster.mjs",
            "t notes KIT-T1 \"orient.mjs runs; flush.mjs too\" | node hooks/agent-roster.mjs",
            "t notes KIT-T1 \"$(node hooks/agent-roster.mjs < p.json)\"",
            "cap bug \"seen: `node hooks/flush.mjs < p.json`\" --project claude-kit",
            "echo $(node hooks/agent-roster.mjs < p.json)",
            "cat <(node hooks/agent-roster.mjs < p.json)",
            "tee >(node hooks/flush.mjs) < p.json",
            "t notes KIT-T1 \"$(cat <(node hooks/orient.mjs < p.json))\"",
            "node hooks/flush.mjs; echo ${X[0]}",
            "node - <<'EOF'\nimport { spawnSync } from 'node:child_process';\nspawnSync(process.execPath, ['D:/kit/hooks/orient.mjs'], { input: '{}' });\nEOF",
            "cat > target/p.mjs <<'EOF'\nimport { spawnSync } from 'node:child_process';\nspawnSync(process.execPath, ['D:/kit/hooks/orient.mjs']);\nEOF\nnode target/p.mjs",
            "node <<'EOF'\nawait import('./hooks/agent-roster.mjs');\nEOF",
            "node <<'EOF'\nimport * as cp from 'node:child_process';\ncp.spawn('node', ['hooks/orient.mjs']);\nEOF",
            "node <<'EOF'\nimport { spawnSync } from './starters.mjs';\nspawnSync('node', ['hooks/orient.mjs']);\nEOF",
            "node hooks/agent-roster.mjs <<'EOF'\n{}\nEOF",
            "node - <<'EOF'\nconsole.log(1);\nEOF\nnode hooks/flush.mjs < p.json",
            "cat > target/x.mjs <<'EOF'\nnode hooks/agent-roster.mjs < p.json\nEOF\nbash target/x.mjs",
            "cat <<'EOF' | bash\nnode hooks/agent-roster.mjs < p.json\nEOF",
            "bash <<'EOF'\nnode hooks/agent-roster.mjs < p.json\nEOF",
        ],
    );
    // Both refuse; the JavaScript says it could not read the line, the port names the run it found.
    for command in [
        "node - <<EOF\nconsole.log('$(node hooks/orient.mjs < p.json)');\nEOF",
        "t notes KIT-T1 \"count: $(wc -l <<< \"$(node hooks/orient.mjs < p.json)\")\"",
    ] {
        let [js, rust] = both(&side, SUB, "Bash", command);
        assert_eq!((js.status, rust.status), (2, 2), "{command}");
    }
    let [js, rust] = both(&side, SUB, "PowerShell", "Get-Content p.json | node hooks\\agent-roster.mjs");
    assert_eq!((js.status, &js.stderr), (rust.status, &rust.stderr));
    assert_eq!(rust.status, 2);
    failed.extend(agree(
        &side,
        0,
        &[
            "node hooks/agent-roster.test.mjs",
            "node hooks/agent-roster.test.mjs > out.txt 2>&1",
            "node hooks/agent-roster.test.mjs > out.txt 2>&1; echo \"exit=$?\"",
            "cd D:/dev/kit && timeout 170 node hooks/agent-roster.test.mjs 2>&1 | grep -E 'FAIL|passed|not ok'",
            "git add -- hooks/agent-roster.mjs hooks/flush.mjs",
            "git diff -- hooks/dispatch-guard.mjs",
            "q code \"node hooks/agent-roster.mjs\"",
            "echo node hooks/agent-roster.mjs",
            "node scripts/code-graph.mjs --query importers-of hooks/agent-roster.mjs",
            "wc -l hooks/agent-roster.mjs",
            "npm run publish:runtime",
            "node --check hooks/dispatch-guard.mjs",
            "node --check \"D:/dev/kit/hooks/agent-roster.mjs\"",
            "node.exe --check hooks\\flush.mjs",
            "t notes KIT-T2016 \"Registration: orient.mjs has no matcher; gate-digest.mjs has matcher compact.\" 2>&1 | tail -1",
            "cap bug \"the gate refused: node hooks/agent-roster.mjs < p.json was only quoted text\" --project claude-kit",
            "t notes KIT-T2022 'the gap: $(node hooks/agent-roster.mjs < p.json) inside a quoted note'",
            "t notes KIT-T2022 \"the gap: \\$(node hooks/agent-roster.mjs < p.json) inside a quoted note\"",
            "t notes KIT-T1 \"orient.mjs is $(wc -l < hooks/orient.mjs) lines; gate-digest.mjs runs on compact\"",
            "t notes KIT-T1 \"tests: $(node hooks/orient.test.mjs 2>&1 | tail -1)\"",
            "diff <(git show HEAD:hooks/orient.mjs) hooks/orient.mjs",
            "tee >(wc -l) < hooks/flush.mjs",
            "t notes KIT-T2029 'the gap: tee >(node hooks/flush.mjs) was not refused'",
            "node - <<'EOF'\nconsole.log(1 + 2);\nEOF",
            "node <<'EOF'\nconst hooks = ['orient.mjs', 'flush.mjs'];\nconsole.log(hooks.length);\nEOF",
            "node <<'EOF'\nimport { readFileSync } from 'node:fs';\nconsole.log(readFileSync('hooks/orient.mjs', 'utf8').length);\nEOF",
            "cat > target/count.mjs <<'EOF'\nconsole.log('plan');\nEOF\nnode target/count.mjs",
            "python - <<'EOF'\nprint(1 + 2)\nEOF",
            "node - <<EOF\nconsole.log(1);\nEOF",
            "node - <<'EOF'\nconsole.log(1);\nEOF\ngit status --short",
        ],
    ));
    check(failed);
    // The main thread may run a hook by hand.
    let [js, rust] = both(&side, "", "Bash", "node hooks/dispatch-guard.mjs < p.json");
    assert_eq!((js.status, rust.status), (0, 0));
}

#[test]
fn a_scratch_probe_is_judged_as_the_hook_judges_it() {
    let side = Side::new("probe");
    let probe = |name: &str, body: &str| {
        side.write(&format!("repo/target/probe/{name}"), body);
        format!("node target/probe/{name}")
    };
    let spawns = probe("spawns.mjs", "import { spawnSync } from 'node:child_process';\nspawnSync(process.execPath, ['D:/kit/hooks/orient.mjs'], { input: '{}' });\n");
    let apart = probe("apart.mjs", "import { spawnSync } from 'node:child_process';\nconst HOOKS = 'D:/kit/hooks';\nconst run = (n) => spawnSync('node', [`${HOOKS}/${n}`]);\nrun('gate-digest.mjs');\n");
    let harness = probe("harness.mjs", "import { hook } from '../../hooks/test-harness.mjs';\nhook('orient.mjs', {}, '.');\n");
    let runner = probe("runner.mjs", "import { spawnSync } from 'node:child_process';\nfor (const n of ['orient']) spawnSync('node', [`hooks/${n}.test.mjs`]);\n");
    let measure = probe("measure.mjs", "import { fitOrientation } from '../../hooks/lib/orient-budget.mjs';\nfitOrientation('x');\n");
    let mut failed = agree(&side, 2, &[&spawns, &apart, &harness]);
    failed.extend(agree(&side, 0, &[&runner, &measure]));
    check(failed);
}

#[test]
fn a_commit_message_or_a_note_that_names_a_hook_passes_and_a_fed_script_does_not() {
    let side = Side::new("claims-data");
    let status = |command: &str| both(&side, "a1", "Bash", command)[1].status;
    for command in [
        "git commit -F - <<'EOF'\nflush.mjs: say why a flush was skipped\nhooks/flush.mjs exits 0 now\nEOF",
        "cat > target/notes.md <<'EOF'\nchanged hooks/flush.mjs\nnode hooks/flush.mjs < p.json\nEOF",
        "cat > target/notes.md <<EOF\nsee ${list[0]} and hooks/flush.mjs\nEOF",
    ] {
        assert_eq!(status(command), 0, "{command}");
    }
    for command in [
        "bash <<'EOF'\nnode hooks/flush.mjs < p.json\nEOF",
        "cat <<'EOF' | sh\nnode hooks/flush.mjs < p.json\nEOF",
        "cat > probe.sh.mjs <<'EOF'\nimport './hooks/flush.mjs';\nEOF",
    ] {
        assert_eq!(status(command), 2, "{command}");
    }
}

#[test]
fn thousands_of_wrapper_words_do_not_grow_the_stack() {
    let side = Side::new("claims-wrapped");
    let command = format!("{}claims --release a2", "env time ".repeat(20_000));
    assert_eq!(run_rust(CHECK, &payload(&side, "a1", "Bash", &command), &side).status, 2);
}

/// Lines of no plain shape that name claims and the flag, a stamp or a hook. The JavaScript let some of them pass.
#[test]
fn only_a_line_of_plain_shape_may_name_what_is_guarded() {
    let side = Side::new("claims-hidden");
    let status = |tool: &str, command: &str| run_rust(CHECK, &payload(&side, SUB, tool, command), &side).status;
    let refused = [
        ("Bash", "q code releaseAgent; cd /tmp/claude-kit-turnstate/claims-stamps; ls"),
        ("Bash", "cd /tmp/claude-kit-turnstate/claims-stamps; ls"),
        ("Bash", "X=/ls claims --release a55dead0 --reason x"),
        ("Bash", "X=/echo claims --release a55dead0 --reason x"),
        ("Bash", "X=/grep claims --release a55dead0 --reason x"),
        ("Bash", "X+=/echo claims --release a55dead0 --reason x"),
        ("Bash", "cd /d/kit; X=/cut claims --release a55dead0 --reason x"),
        ("Bash", "echo 'claims --release a55dead0 --reason x' | X=1 bash"),
        ("Bash", "echo 'claims --release a55dead0 --reason x' | X=/bash node"),
        ("Bash", "X=/echo node hooks/flush.mjs"),
        ("Bash", "q code 'node hooks/flush.mjs' | X=/cat bash"),
        ("PowerShell", "ls (claims --release a55dead0 --reason x)"),
        ("PowerShell", "echo (claims --release a55dead0 --reason x)"),
        ("PowerShell", "echo @(claims --release a55dead0 --reason x)"),
        ("PowerShell", "echo -InputObject:(claims --release a55dead0 --reason x)"),
        ("PowerShell", "cd D:\\kit; grep x (claims --release a55dead0 --reason x)"),
        ("PowerShell", "head { claims --release a55dead0 --reason x }"),
        ("PowerShell", "echo {claims --release a55dead0 --reason x}"),
        ("PowerShell", "echo (node hooks/flush.mjs)"),
        ("PowerShell", "echo @(node hooks\\flush.mjs)"),
        // An unclosed quote.
        ("PowerShell", "echo (claims --release a55dead0 --reason \"x)"),
        ("PowerShell", "echo @(claims --release a55dead0) 'x"),
        ("PowerShell", "echo (node hooks/flush.mjs) \"x"),
        ("PowerShell", "echo x;(hooks/flush.mjs) \"x"),
        // Subscripts and other ways to begin a line.
        ("Bash", "a[$(x)]=/ls claims --release a55dead0 --reason x"),
        ("Bash", "a[\"]\"]=/echo claims --release a55dead0 --reason x"),
        ("Bash", "a[0]=/echo claims --release a55dead0 --reason x"),
        ("Bash", "a[$(x)]=/echo node hooks/flush.mjs"),
        ("Bash", "a[$(x)]=/ls hooks/flush.mjs < p.json"),
        ("Bash", "2>/tmp/echo claims --release a55dead0 --reason x"),
        ("Bash", "./echo claims --release a55dead0 --reason x"),
        ("Bash", "'echo' claims --release a55dead0 --reason x"),
        ("Bash", "echo x & claims --release a55dead0 --reason x"),
        ("Bash", "echo \"it's\" $(claims --release a55dead0) \"it's\""),
        ("Bash", "echo \\' $(claims --release a55dead0) \\'"),
        ("Bash", "echo x > /dev/null/../claims --release"),
        ("PowerShell", "echo \u{2018}'\u{2019} (claims --release a55dead0) '"),
        // The folder of the stamps.
        ("Bash", "cd /tmp/claude-kit-turnstate/claims-stamps"),
        ("Bash", "head /tmp/claude-kit-turnstate/claims-stamps/a.json"),
        ("Bash", "cut -c1-40 '/tmp/claude-kit-turnstate/claims-stamps/a.json'"),
        ("Bash", "grep -r . \"/tmp/claude-kit-turnstate/claims\"-stamps"),
        ("Bash", "tail -1 /tmp/claude-kit-turnstate/claims-stamps/a.json"),
        ("Bash", "wc -c /tmp/claude-kit-turnstate/claims-stamps/a.json"),
        ("Bash", "q lines /tmp/claude-kit-turnstate/claims-stamps/a.json"),
        ("Bash", "q code nonce --dir /tmp/claude-kit-turnstate/claims-stamps"),
        ("Bash", "t decide --file /tmp/claude-kit-turnstate/claims-stamps/a.json"),
        ("Bash", "git commit -F /tmp/claude-kit-turnstate/claims-stamps/a.json"),
        // An entry behind an assignment or in a group.
        ("Bash", "X=1 hooks/flush.mjs < p.json"),
        ("Bash", "(hooks/flush.mjs < p.json)"),
        ("Bash", "{ hooks/flush.mjs < p.json; }"),
        ("Bash", "X=1 sudo ./hooks/flush.mjs < p.json"),
        ("PowerShell", "& hooks/flush.mjs"),
        ("PowerShell", "echo (hooks/flush.mjs)"),
        // Harmless, and refused all the same: how such a line runs is not worked out.
        ("Bash", "cargo test -p rg-claims --test claims --release"),
        ("Bash", "cargo test --release claims"),
        ("Bash", "cargo test -p rg-claims --release -- claims"),
        ("Bash", "sudo git commit -m \"claims --release\""),
        ("Bash", "t notes RDG-T1 \"`rg-claims` core: `cargo test --release` passes; claims table\""),
        ("Bash", "cd rapid-game/rust/core/rg-claims && cargo test --release && t notes X \"claims done\""),
        ("Bash", "echo the form \\<\\(node hooks/agent-roster.mjs\\) is a process substitution"),
        ("Bash", "bin/q code 'claims --release'"),
    ];
    let passed: Vec<_> = refused.iter().filter(|(tool, command)| status(tool, command) != 2).collect();
    assert!(passed.is_empty(), "let through: {passed:#?}");
    for (tool, command) in [
        ("Bash", "X=1 echo 'a note about claims'"),
        ("PowerShell", "echo 'claims --release (main thread only)'"),
        ("PowerShell", "q code \"claims --release\""),
        ("PowerShell", "echo (Get-Date)"),
        ("Bash", "q code \"releaseDead\" --path hooks/lib 2>/dev/null | head -5"),
        ("Bash", "echo 'claims --release $(x) <y>' 2>&1 | cut -c1-40"),
        ("Bash", "t notes KIT-T1 'claims-stamps holds one file per call'"),
        ("Bash", "git commit -m 'claims --release is main-thread only'"),
        ("Bash", "ls hooks; git diff -- hooks/flush.mjs"),
    ] {
        assert_eq!(status(tool, command), 0, "{tool}: {command}");
    }
}

/// Where the port is meant to answer otherwise: lines the JavaScript refused because its reader could not read them,
/// which the port reads, or which name no script at all.
#[test]
fn an_unreadable_line_that_runs_no_hook_passes_here() {
    let side = Side::new("unread");
    for command in [
        "node hooks/agent-roster.test.mjs; echo \"exit=${PIPESTATUS[0]}\"",
        "echo \"abc",
        "ls # list",
        "cat > target/plan.txt <<EOF\nit's\nEOF\necho $(date)",
        "cat > target/edit.mjs <<'EOF'\nimport { writeFileSync } from 'node:fs';\nwriteFileSync('hooks/land-alert.mjs', 'x');\nwriteFileSync('a.rs', 'scope.spawn(|| 1)');\nEOF",
    ] {
        let [js, rust] = both(&side, SUB, "Bash", command);
        assert_eq!((js.status, rust.status), (2, 0), "{command:?}\n{}\n{}", js.stderr, rust.stderr);
    }
}
