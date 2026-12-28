---
id: KIT-T2506
title: Agents working on the same project coordinate builds: one shared build round, edits wait for it instead of being refused
type: feature
status: todo
priority: medium
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T02:48:11Z
updated: 2026-12-28T02:48:11Z
---

## Description
Chris 2026-12-27: "I think one thing we need to do is create a system that allows agents working on the same project to coordinate builds." and "I do not want file writes while there is a build running." By questionnaire the same evening he also signed moving the build runner from Node to Rust.

PROPOSED SHAPE (not his ruling). One coordinator for each project folder, in Rust, inside the hook service that already runs. A build is a round:
1. An agent asks for a build. Others that need one join the same round.
2. The round waits for edits under way to land, then for a short quiet gap (the debounce), with a cap so it always starts.
3. Writes close. One build runs for everyone in the round.
4. An edit sent meanwhile waits and lands when the build ends. It is not refused.
5. Each agent gets its own result. Writes open again before the next round.

FACTS READ 2026-12-27
- 1,077 of 1,621 refusals in 48 h were edits refused for another writer's running build (gate-strictness record).
- hook-holder-beat refuses such an edit at once (rust/crates/hook-holder-beat/src/lib.rs, refusal()); nothing queues it. KIT-D167 item 4 chose "refused, never queued or waited".
- The hook client waits up to 300 s for one service answer (hooks/service-module/client.js SERVICE_WAIT_MS). The limit of one check comes from kit_store::hook_limits; not read.
- Queued builds of one package already share a compile, up to 4, but not --lib tests (KIT-T2463).
- scripts/broker/build-run.mjs started 21 powershell and 9 tasklist programs in one 30 s sample.

OPEN
- A build longer than the wait limit: what the held edit does then.
- KIT-D115 bars long agent waits; a held edit is one bounded wait.
- Builds back to back must not starve the edits.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T1856, KIT-T2449, KIT-T2443, KIT-T1996, KIT-T2463, KIT-T2339

Chris 2026-12-27, right after the ruling: 'There is no reaosn multiple agents shouldn't be able to write and edit different files in a repo.' 'They should NOT try to run builds on top of each other.' Read with KIT-D240 this gives three rules: (1) agents on different files write freely while no build runs; (2) one build at a time in a project, shared by all who need one; (3) a write sent during a build waits and lands when it ends, never refused. The build runner's move to Rust was signed the same evening by questionnaire.

Chris 2026-12-27: 'They should find ways to use the time between builds if they can, but they should run one sycnronized build or at least schedule a series of builds that are affected by other files. I don't know if I'm makign sense, but there absolutely needs to be a way to edit multiple files at once in the same repo and not step all over build dependencies.' Adds to the shape: (4) while a build runs an agent works on what that build does not compile: other crates, docs, reading, its next change; (5) builds that depend on each other's crates are one shared build or a series in dependency order. Slices: 1 an edit waits for the build instead of being refused; 2 the shared build round, in the Rust build runner; 3 agents are told at session start how to use it.

Chris 2026-12-27: 'All of this needs LOGS. Because the next time this shit is a problem, I need receipts.' Each slice ships its part of the log. Slice 1: one line for each edit that waited or was refused (time, project, agent, file, holding build and who started it, how long, outcome, kit version). Slice 2: one line for each build (who asked, who shared it, queued, started, ended, result, kit version). One command prints both for a project and a time span. Today's only record, gate-strictness.jsonl, keeps the last 5000 events, cuts each line at 200 characters and holds no wait times.

Slice 1 landed 2731b364 (not published). An edit held by another writer's build waits up to 105 s and lands when the file is free; a build queued before it gets 5 s to take the file first; log in claude-kit-state/build-log/<day>.jsonl (kind edit). Tests: hook-holder-beat wait 12, batch_over 2, port 4, refusal_budget 1, standing_claim_budget 3; kit-broker 14 by name; hook-service whole_events 4, load 1, excess 8. Open: a stopped turn is not seen by the service (logs landed); a queued build blocked longer than 5 s can still start on top of an edit; the whole-event timing row still counts the wait; hook-file-rules broken_crates/messages.rs still says to run the builds --wait the refusal names; build_hold_message is now unused outside its test.

2026-12-27, Claude's choices after the plan (KIT-N030), all reversible, none a ruling of Chris: (1) The plan's first step was new Node code in the runner. Dropped: he signed the runner's move to Rust, so the shared round is built inside the Rust runner. The relief comes later for it. (2) A held edit may wait up to 240 s instead of 105 s; CLAUDE_KIT_EDIT_WAIT_S turns it back. (3) The runner is switched per project; default Node until reviewed. Read in source: when a layer above the edit check runs out of time (client.js 300 s, module.js) the edit is refused, never let through. Still open for Chris from the plan: shell commands that rewrite sources during a build (git pull, cargo fmt), and builds he starts by hand.

Landing 3 and the Rust part of Landing 1: 1b202b4e, pushed, not published. Edit check limit 255 s (EDIT_LIMIT_MS), wait 240 s, drain 270 s, LONG_LIMIT_MS and IN_FLIGHT_S unchanged; POST /cancel/<tool_use_id> ends a stopped edit's wait (outcome stopped); a hold with a round field gets neither exception. Tests: hook-holder-beat wait 18 passed, hook-service swap 9 passed, service-module.test.mjs 48 passed, limits and parity 2 passed. Engine probe (claude plugin test, 2.1.358): a call held 20 s was answered; 255 s and the stop signal in a live session are not verified. The round record needs label, cwd and by besides the planned fields, or the refusal and the log line show undefined or null. Gaps: a stop is not heard by an event judged by hook-service --answer, nor from Codex.

2026-12-28 04:15Z, live check of 2731b364 in a throwaway crate: a real Edit met another writer's 50 s build, waited 50278 ms, landed after the build's end, start and end line in build-log/2026-12-28.jsonl. 1b202b4e reviewed by the coordinator, no defect found; its publish was refused because the runner agent's uncommitted program list names kit-build. Still to check once it is live: a wait past 105 s and a stopped one (midbuild-crate in the scratchpad, build.rs sleeps 140 s).

2026-12-28, live checks of 59524fbb (240 s wait) in the throwaway crate. FOUND: an edit landed inside a running build. Build asked 04:21:38.454Z, hold written 04:21:40.372Z, edit landed 04:21:41.327Z: admitted before the hold, landed after it; the start check skips edits begun after the build asked. Sent to the Rust runner agent; the Node runner keeps this gap until a project is switched. Second edit, sent while the hold stood: result in build-log/2026-12-28.jsonl.

2026-12-28 04:22:15Z: the second live edit also landed inside the running build (hold written 04:21:40.372Z), unlogged. Cause read in source: rust/crates/hook-holder-beat/src/batch_continue.rs lets a writer continue for 120 s after an earlier edit of the crate. No ruling found for it; KIT-D240 forbids it. The edit-wait agent removes this and the other exceptions (own broken crate, the build's own writer, a session against its own agents) and logs any pass under a hold. The live check of a wait past 105 s is still owed after that.

537f2a1c: the write guard (rust/crates/hook-holder-beat) holds an edit of any file a running build compiles, whoever started the build (KIT-D240). Removed: the pass for the rest of a landed batch, the pass for a repair of the writer's own broken crate, the pass for the writer's own and its session's build. A pass beside a build leaves one log line with its reason. Tests: hook-holder-beat running_build 9 passed (7 red before), wait 15 passed; batch_over 2, port 4, refusal_budget 1, standing_claim_budget 3. Open: an edit that passes the guard opens no edit window unless its writer already has one (write_window.rs with_own returns None), so a build that starts between the guard's pass and the write still gets the edit; builds the broker starts itself carry no scope and hold no file.

2026-12-28 04:39Z, live check of 537f2a1c passed: with an edit of the crate landed just before (the old exception's case), an edit sent into another writer's 140 s build waited 131679 ms, past the old 105 s cap, and landed 1 s after the build's end; start and end line in the build log. Still owed: a stopped turn live; the start gap (runner agent, admitted marks); the Rust runner's review and its switch for MarbleQuest.

2026-12-28: the automated security review of e5f42b52 found that the Rust runner's log line can hold a secret from a command's arguments and program output from a quiet run (rust/crates/kit-build/src/log.rs). Sent to the runner agent; both must be fixed or disproved before the runner is switched on for any project.

2026-12-28 05:02Z, live trial of the Rust runner (0e5b753b) in a throwaway crate, switch in the test's own budget file. Three library test runs asked within 0.6 s: own output and exit codes right (0, 0, 101), one compile, no program started while waiting, start and end lines logged. FAULT: two that asked within 4 ms were both granted in one folder (28 of 14 cores, no round). Sent to the runner agent. MarbleQuest stays on Node until this is fixed and the independent review is in.

2026-12-28: independent review of the Rust runner done and saved as a kit note. Must be fixed before any project is switched on: the double grant, an edit's mark that can lapse before the edit lands, verbose cargo opening the sources early, a broken crate compiled twice per build. All 14 findings are with the runner agent. After its fixes: publish, repeat round-live.mjs, then MarbleQuest.

2026-12-28: a second automated security review (of c50c1f19) found masking gaps with global options, aliases and cargo run without --. Sent to the runner agent as one fail-closed rule: words after -- stay readable only for test, bench and nextest.

Independent review and two security reviews of the Rust runner worked through: commits b9d43d1b, 76585e0d, 8e1095b3, 619af4be, 23b87e9c, c50c1f19, ff238a88, f0010926 and the one after it. Left on purpose: pid reuse (needs a process start time in every record), members skipped while the leader still holds its cores (not measured), the Node runner does not wait for marks of edits on their way, doc tests cannot be held back once cargo starts them, the round record's version is not checked, the last output lines are awaited 1 s, git calls of the alignment have no limit. Rust and Node halves must be published together.

2026-12-28 06:42Z: MarbleQuest switched to the Rust runner (~/.claude/claude-kit-build-budget.json, runner; delete the entry to go back). Published 2d596014. Live proof in a throwaway real repo: four builds asked at once, one grant, one compile, exits 0,0,101,0, 0 programs started while waiting; an edit sent mid-compile waited about 42 s, landed 0.34 s after the last build let the sources go, start and end logged. cargo check -p marblequest-music in MarbleQuest: exit 0 through the Rust runner, logged. A folder that is no git repo is outside the edit guard: two earlier edits passed unlogged because the test crate had a fake .git. build-sweep.test.mjs passes on the committed code (49 of 49); it is red only with another session's uncommitted edits. Next: agent instructions and the log reader.

Two landings. 1c1c9e3b: builds --log [project] [--since 2h] [--failed], written in Rust (kit-build log), builds only hands over. fed07268: the EDITS AND BUILDS section (677 characters) in hooks/lib/rule-block.mjs, printed by the session-start rules message (7,059 bytes of 9,500) and the subagent start (9,322 of 9,323 bytes); not in the agent definitions. To pay for it the subagent guide lost five lines: source edits by Edit, what is never gated, target folder, edit and run in separate messages (all said by the rules before it) and the kit-hook probe line (now said only by the hook-entry-run refusal). builds --wait advice for an edit removed from 20 agent files, docs/wait-rule.md, docs/delegation.md, commands/drain.md, commands/work.md, the broker wait gate and the half-batch refusal. Tests: rule-block 43, agent-gate-guide 26, subagent-guide-size 7, rules-start 20, gate-digest 14, query-gate-replacement 77, wait-poll 38, agent-timeout-rule 172, sync-rule-block-agents 12, orient-overflow 24; cargo rule_block 5, rules_start 5, subagent_gate_guide 9, holder-beat running_build 9 + batch_over 2 + port 4, broker-wait-gate port 4, kit-store agent_gate_guide 2 + dispatch::compare 2, kit-broker tests_holes 3. Live only after the next publish. Gaps: Node-runner builds are not in the log (only their handing over); the implementer definition still says to stop when git status shows edits by others, against the first new line; hooks/stat-cache.test.mjs orientation size case is red, and was before this change (10,655 bytes at 1c1c9e3b, 11,411 with it, limit 9,500).

2026-12-28: slice 3 done. fed07268 (agents and sessions are told at start), 1c1c9e3b (builds --log), 70bb31d1 (the standing rule and the implementer line that told an agent to stop at others' edits now say to leave them as they are, by KIT-D167; reversible). Subagent start message has little room left. Still open: debounce between rounds, stopped-agent live test, scripts and git pull writing during a build, Node builds missing from the log, KIT-D239.

Debounce built in the Rust runner: a build that waited for an earlier edit starts 15 s after the last such edit landed; later edits neither start nor extend it; a quiet-time ticket holds nobody up and, with more than 1 s left, stays out of another build round; off switch quiet in the budget file. Measured on MarbleQuest, read only (write ledger 2026-12-23 to 28, 2922 confirmed .rs/.toml edits, 16 writers; 254 run records): a landing to the same writer next send p50 0.7 s, p75 3.5 s, p90 41 s, within 15 s 88 percent; of the 438 gaps over 3 s: p25 8 s, p50 13.5 s, p75 133 s, within 10/15/20/30 s 33/54/57/60 percent. Last edit to own next build (n=203): p25 6.5 s, p50 18 s, p75 187 s. Added wait: 150 of 254 run outputs show a held start for an earlier edit, so at most 15 s each, about 37 min in all, about 9 s a run; history is from the refusal era. Limits: only an edit that left a window (waited or was refused) is seen, not one that passed freely; a build that asked after the edit landed has no quiet time and may start during another one. Tests: kit-build quiet 10, queue 6, grant 6, admitted 6, build_log 9, log_reader 6, round 12, run 7, stopped 4, verbose 2; kit-broker slots tests 24. Not published.

2026-12-28 07:40Z: runtime 9a588222 live. Live proof of the debounce in the throwaway repo: an edit waited 31 s and landed 0.07 s after the build; a second edit landed 0.6 s later; two builds asked meanwhile paused 15 s ('the quiet time after an edit'), then shared one compile holding both edits. A new agent quoted the EDITS AND BUILDS block word for word, so new agents do receive it. Next: shell commands that write sources during a build; KIT-D239.

2026-12-28 d657fc57 (not published): a shell command that rewrites sources now waits for a running build as an edit does (new check shell-hold: hook-shell-writes hold.rs and rewrites.rs; wait loop shared from hook-holder-beat hold_wait.rs; tree predicate kit-broker tree_hold.rs). Tests: hook-shell-writes hold 14 (10 red with the wait off) and shell_writes 8; hook-holder-beat wait 15, running_build 9, port 4, batch_over 2; hook-core wiring 5; hook-service whole_events 4 (1 ignored), hooks 1; kit-broker slots 24; kit-build log_reader, admitted, quiet 22; kit-store hook_limits 1. Added per ordinary shell call with no build: about 0.5 ms, git pull about 3 ms (debug build, machine not quiet). Open: the Rust runner waits at most 120 s for a mark, so a longer command loses its protection; the Node runner reads no marks; a background command's mark is left to lapse; a line that builds takes no mark; unknown writes (scripts, npm) are only counted beside a build; a command another check refuses still waits first; when the service does not answer, the JavaScript hooks have no such wait.

2026-12-28: automated security review of d657fc57 (shell commands wait for builds): a command judged before its wait could discard an edit that landed during it; a network path in a command was probed before approval. Both sent back to the agent; d657fc57 is not published and must not be until both are fixed.

2026-12-28: automated security review of 75600e88 (read-only commands run with a note, KIT-D239): eight gaps, one cause, a list of dangers over an open default. Sent back for one rewrite as a short closed list; not published until then. Choice recorded: one rewrite, no rounds of single patches (lesson of KIT-T2389).

2026-12-28 security review of d657fc57, both findings true and fixed in the commit after it: (1) other checks judged a command before its wait; the hold now runs before them (Check::runs_first, hook-core run.rs) and a command that can discard work ends with 'the build has ended; run it again' (hook-service test after_wait, red before). (2) paths named by a command were probed before approval; only local paths are looked at (test network_paths). Left: between a check's judgement and the command's start another edit can still land, as for any command without a build; no edit waits for a running command. Calls that do not wait now run the hold before the other checks, not beside them.

2026-12-28: d657fc57 and eadd8d3d (shell commands that rewrite sources wait for builds) read by the orchestrator: the order hold, then checks is right; no fault found. Publish waits for the rewrite of the read-only proof, which sits on the same main. After the publish: live test of a git pull held by a build, of a stopped agent mid-wait, and the hook's added time on an ordinary shell call on a quiet machine.

2026-12-28: security review of eadd8d3d: four gaps in how the shell hold finds a command's folder and which commands may run right after a wait. One last commit by two closed rules; choice recorded: no further round, since a miss leaves the command as it behaves today. Later findings are filed, not patched the same turn.

Last commit of the held-command reading, by two rules: only git pull/merge without a discarding option, git submodule update --init (--recursive), cargo fmt/add/update/remove, rustfmt and taplo fmt run straight after a wait; a folder the line does not surely name is not guessed. Left open, no further round: GIT_DIR=/GIT_WORK_TREE= prefixes are not read; only a leading ~ counts as an expansion (8.3 names carry one inside); a top-level cargo command with several candidate folders holds the first only. rewrites.rs is 310 lines (warning at 300).

2026-12-28: security review of 56435b32 (closed list of read-only forms): seven gaps in rare shapes. Last commit only removes forms (variables, PowerShell, uniq, most of builds). Choice recorded: no further round after it.

2026-12-28: 84c27d8c (read-only proof cut to the bone): 10 of 188 recorded refusals would run with a note, too few for KIT-D239. Choice recorded: add cd to a literal folder, q's read verbs, newline as separator, --include/--exclude; about 71 of 188 by the agent's count.

2026-12-28 08:32Z: runtime 84c27d8c live. Live proof in the throwaway repo: git status ran at once during a build; git pull waited 46 s and ran as the build ended; an agent stopped while its edit waited: the edit never landed, no mark left, logged 'stopped' after 2 s. Open: added time of the shell hold on ordinary calls; the read-only list being widened by cd, q and newline.

2026-12-28: 4b502d32 published: 80 of 188 recorded read refusals now run with a note (KIT-D239); 69 of the rest hold a variable or backtick. The shell hold adds about 1 ms per call (18 live calls).

## History
- [2026-12-28 02:48] (created) feature — Agents working on the same project coordinate builds: one shared build round, edits wait for it instead of being refused
- [2026-12-28 03:20] (landed) 2731b364 An edit held by another writer's build waits in the gate, and every wait is logged (implements KIT-T2506)
