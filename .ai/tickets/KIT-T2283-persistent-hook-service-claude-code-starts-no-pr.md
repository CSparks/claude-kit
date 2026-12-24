---
id: KIT-T2283
title: Persistent hook service: Claude Code starts no process for a hook event, one resident local service answers it
type: feature
status: doing
priority: medium
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T17:39:31Z
updated: 2026-12-24T18:43:46Z
---

## Description
Chris 2026-12-24: "Is there not a way to switchboard those programs to stop the repeated launches?" "Like a persistent API." "Build it."

Claude Code starts bash and node for every hook. KIT-T2257 measured in a node test that each start freezes the thread that starts it, up to 1.7 s (Claude Code's own thread was not traced), and left a resident daemon as "Not built". This ticket is that daemon: Claude Code starts no process for a hook event the service can answer.

Facts read 2026-12-24 (code.claude.com/docs/en/hooks; Claude Code 2.1.358):
- Hook type "http" POSTs the event JSON to a URL. SessionStart does not take it. onFailure "block" has no effect on Stop and SubagentStop.
- Default on a failed connection, a non-2xx status or a timeout: the call proceeds unchecked.
- In auto mode an updatedInput without permissionDecision can get the call denied; the stated exemption covers command hooks only. row-tag, build-wrap, broker-agent-tag and claims-release-gate mention updatedInput.
- The page does not say http hooks work in a plugin's hooks.json.
- In-process plugin hooks (mods) have $.http.fetch, can rewrite a call, and can deny from .catch when they fail. Whether loopback is allowed: not checked.

Design constraints:
- Wrap runShared and the lanes of KIT-T2257. check-sandbox imports a script once per process, so a lane serves one call; the service may keep lanes started ahead.
- cwd comes from the payload; session environment has to be forwarded.
- Reuse the lease, successor and lifetime rules of server/resident.mjs. Requests need a token: a web page can POST to localhost.
- Service down never passes a gate unchecked, and never leaves a session unable to run a command.
- hooks.json, compat-core.mjs, compat-run.mjs and hooks/lib/shared-run/ belong to the KIT-T2257 agent until it lands.

Acceptance:
- Processes started by claude.exe itself per Bash call, counted before and after in a fresh session.
- Every gate gives the same answer as before.
- The service killed mid-session is recovered without an unchecked call.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T291, KIT-T290

### Spike 2026-12-24 (Claude Code 2.1.358, Windows, 5 `claude -p` sessions on claude-haiku-5-5, `--setting-sources project`, one scratch plugin at a time)

Scope: Chris ruled "build it in rust entirely", so the Node service was not started. No service file exists in the repo. Scratch: `%TEMP%\kit-t2283-spike` (`run.mjs` driver and listener, `http-plugin`, `module-plugin`, `out/*.jsonl` and `out/*.debug.txt`). Machine CPU before the runs: 25 to 53%, so times below are not results.

**Recommended route: the in-process module, hook `tool.call` with a `.catch`, plus the `classic.*` events.** It kept rewrites working under the normal permission check and could fall back to the old launcher. The http route can only refuse when the service is down.

a. **Http hooks in a plugin's hooks.json: yes.** UserPromptSubmit, PreToolUse, PostToolUse and Stop each reached the listener.

b. **updatedInput over http in auto mode.** Without a decision: not denied, once, on a harmless rewrite. The auto-mode check judged the rewritten command (a side query follows in the log) and allowed it. So a denial stays possible, not seen. With `permissionDecision: "allow"`: the log says "Hook approved tool use for Bash, bypassing permission prompt" and no side query follows. In default mode the same rewrite of `touch` needed approval without a decision and ran with "allow". So "allow" skips the permission check and is not acceptable as the fix.

c. **Listener down, onFailure "block": both Bash calls refused** (ECONNREFUSED), `echo hello` too. A 500 and a non-JSON body were refused the same way. No gate passed unchecked, but the session could run no Bash command until the service was back. Stop with the service down passed unchecked, seen in the log: "Stop http hook failed; not blocking (onFailure: "block" is ignored on Stop)". SubagentStop over http: not tried.

d. **Environment.** Http headers carry a variable named in `allowedEnvVars`; one not listed arrives empty. `$CLAUDE_PID` arrived empty although listed (the driver had removed it from the child's environment; Claude Code sets it for command hooks). A header is fixed text in hooks.json, so each variable needs its own.
- The module read `SPIKE_FORWARDED` with `$.env.get` (names must be string literals), and `$.process.hookEnv()` gave the session's own set: CLAUDE_CODE_SESSION_ID, CLAUDE_PID, CLAUDE_PROJECT_DIR, CLAUDE_PLUGIN_ROOT, CLAUDE_PLUGIN_DATA and others.
- Read by non-test hooks (`q code` over hooks/, names only; use not traced): CLAUDE_HOME, CLAUDE_PLUGIN_ROOT, PLUGIN_ROOT (Codex), CLAUDE_PROJECT_DIR, CLAUDE_CODE_SUBAGENT_MODEL, CLAUDE_CODE_GRAPH_CACHE, CODEX_HOME, PATH, CDPATH, HOME, XDG_CONFIG_HOME, NODE_OPTIONS, GH_REPO, GIT_OPTIONAL_LOCKS, GIT_DIR, GIT_WORK_TREE, GIT_CEILING_DIRECTORIES, GIT_COMMON_DIR, the temp variables (lib/temp-variables.mjs), KIT_VITE_PORT, and CLAUDE_KIT_ + RUNTIME, REGISTRY, LIVE, REPO, HOLDERS_DIR, TURN_STATE, SEARCH_LOG_DIR, NOW, BUG_STORE, ALLOW_FABLE, ALLOW_STASH, ALLOW_LIVE_TREE, ALLOW_LICENSE, WRITE_SETTLE_MS, UNBOUNDED_AI, TRANSCRIPTS_BASE, TASKS_BASE, REAP_STAMP_DIR, PIN_FETCH, OWN_OWNERS, LIVE_TREE_MINUTES, DIFFICULTY_SINCE, DATA_SYNC_HOME, CONTEXT, CACHE_DIR, BROKER_GATE, GATE_DRY_RUN, HOOK_LIMIT_MS, RULES_APART, SHELL_CHECKS, CLAIMS_STAMP, RUN_WINDOW_END, BUILD_WRITER. The list is from a text search and may miss a name built another way.

e. **In-process module.**
- Loopback: `$.http.fetch` reached 127.0.0.1. A Windows named pipe as `socketPath` was refused: "a network location is not reached from here". So on Windows: TCP on 127.0.0.1 with a token.
- Rewrite in auto mode: `next({ ...e, command })` from `tool.call` ran the rewritten command, and the auto-mode check judged it first (side query in the log). Not run in default mode.
- `.catch` ran on a refused connection, on a non-JSON body and on a hang (fetch `timeoutMs` 8000), and ran the stand-in launcher with `$.process.run`: it refused one command, rewrote another and passed a third.
- One plugin folder held both the module and command hooks (SessionStart, PreToolUse). The command hook got the rewritten command.
- Events that reached the module: tool.call, classic.SessionStart, UserPromptSubmit, PostToolUse, Stop, SubagentStart, SubagentStop, SessionEnd. Hooked but never raised in these runs: PreCompact, PostToolUseFailure. Only Bash was tried on tool.call.
- Stop: a module's `{ block }` made the session go on, both from the service's answer and from the fallback after a 500.
- Context reached the model from tool.call, classic.PreToolUse and classic.UserPromptSubmit.

**Extra observations.**
- Slow answer, 5 s: both routes waited and then ran the call (http with `timeout` 20, module with `timeoutMs` 8000). The module's PostToolUse waited 5 s too. An http hook running past its `timeout`: not tried.
- Self-start: yes. The `.catch` ran a script that started a detached listener; the next call was answered by it, and it outlived the session by about 82 s until its own timer ended it. That start still costs a process started by claude.exe. Two sessions starting it at once: not tried.

**What the planner has to design around.**
1. The payloads differ. `tool.call` gives the tool, its arguments, tool_use_id and, in a subagent, agentId. It has no cwd, session_id, transcript_path or permission_mode, which http and command hooks get. `$.session.info()` gave transcriptPath and `$.process.hookEnv()` the session id; the types offer `$.session.cwd()`. Where permission_mode, effort and model come from at tool.call, and whether `$.session.cwd()` equals the payload cwd inside a subagent: not checked. The other classic events carried the full payload.
2. A `.catch` that throws leaves the hook skipped, so the call goes on unchecked (reference text, not tried). The fallback must catch its own errors and refuse.
3. If the module does not load (switched off, a load error, an older version), nothing gates the call. Not tried; needs a check, for example a command hook at session start.
4. Codex reads the same hooks.json (its own description). Whether it runs or tolerates `modules`: not checked. The command lines may have to stay for it.
5. Returning from `classic.PreToolUse` without `next` skipped the command hook beneath it (seen). Gate on `tool.call` and call `next`.
6. The validator wants `modules` as a list of one path, event names as literals, and shared hooks declared at the top of the file.
7. Time bounds, from the types: fetch and process.run 30 s by default, 10 minutes at most; a hook's `$` calls do not count against its 10 s budget, up to 20 minutes on tool.call.

**Not done.** Processes started by claude.exe per Bash call were not counted, before or after. No interactive session was run, so typing delay was not measured. Installed plugins (only `--plugin-dir` was used), a long kit-style rewrite under auto mode, and calls from two sessions at once were not tried.

### Spike addendum 2026-12-24 (from the same logs, no further sessions)

- **Why the module route, corrected.** Rewrites do not separate the two routes: on both, every rewritten call without "allow" went to the auto-mode check (2.6 to 5.3 s, under load) and was allowed. What separates them: with the service down the module can fall back to the old launcher and can still refuse a Stop; over http Bash is dead and Stop passes unchecked. No command-hook rewrite was run as a baseline.
- **Keeping both layers keeps the process starts.** With module and command lines in one folder, the command hook still ran on every call that went on (classic.PreToolUse took 2.3 to 2.6 s each time, under load). So keeping the old lines for Codex, or as the net for a module that did not load, saves nothing; removing them leaves "module not loaded" as the path where every gate is silently off. The planner has to settle this first.
- Answering `classic.PreToolUse` without `next` logged "nothing beneath it ran". By the types the user's and other plugins' settings hooks also sit beneath, so theirs may be skipped too: not tried.
- **Refusals look different.** Over http: `PreToolUse:Bash hook error: <text>`, and the call is listed in the result's permission_denials. From the module's `{ deny }`: `<tool_use_error><text></tool_use_error>`, permission_denials empty. The model placed tool.call context after the command and classic.PreToolUse context before it. This bears on "every gate gives the same answer as before".
- **Token over http (inference).** Url and headers are fixed text plus variables of the launch environment, so a token or port made after launch cannot ride that route. A module reading a token or port from a lease file with `$.fs`: not tried.
- `socketPath`: only a pipe name (`\\.\pipe\...`) was refused. A socket file path on Windows: not tried.
- Self-start worked through a helper script that detached the service with no inherited pipes. By the types a child of `$.process.spawn` or `open` ends with the session, so those do not fit a shared service.
- The fallback was started by claude.exe itself (its parent id equals CLAUDE_PID); each command hook had another parent, a different one per call. Loopback fetches took 1 to 13 ms (under load, not a result).
- Also not tried: a module `{ block }` on SubagentStop (the event only arrived), PowerShell, Write or Edit on tool.call, a module rewrite in default mode, the hooks worker lost mid-session.

kit-broker share 1 (scope traced per export, hooks reach): left out as daemon/CLI only: test-exe-copy.mjs (hooks only print its path), build-probes commitFreeBytes/commitFreeFor/gameRunning, land-anchor.mjs, stale-envelope.mjs, log-sweep.mjs, stall.mjs, result.mjs writeJob/writeResult/readResult/ensureDirs (only list_queue ported), finished-log recordFinished/finishedLine, red-run recordRun/redRunRefusal (only ticket_notes), alias packageScoped/runsNextest, cargo-lock readLockMemo, lock acquire/release/heartbeat. Gap in every port list: hooks reach scripts/broker/{detached-run(locateRun), health-read, summary, pin-scope} through await import(), so no share holds them.

Chris 2026-12-24: "Keep Opus on the core." Read as: hook-core, the resident service and the in-process connector go to an Opus agent; Sonnet agents keep the library shares and take the hooks one each.

Before the deploy (reports of the sessions that stopped 2026-12-24, not re-run here). (1) Publish from a clean export of main: the checkout holds other writers uncommitted edits. (2) a099048f and 5702fd3e are on main, not published. source-shell-gate-wrapped, -wrapped-runners and -wrapped-copies were cut off by the time limit, store-shell-gate did not run, most other source-shell-gate files were not rerun on the final code: run them first, one per call. (3) hooks/gate-protocol.test.mjs has 1 failing case of 68, with and without the KIT-T2257 wiring. (4) The port must carry from a099048f: test and [ are trusted only with literal operands and no -v; the docker --rm flag is not a delete; bash runs nothing from an escaped substitution. (5) KIT-T2286 is an open hole in the JavaScript source gate; the port keeps the present answer until it is fixed. (6) KIT-T2257 stays unwired; keep D:/dev/.kit-t2257-suite, scripts/hook-wiring-diff.mjs and scripts/shell-check-cost.mjs. (7) Tell the groundswell song session when the deploy is done; it resumes only on the word of Chris.

Automated security review of 55213c7d, three findings sent to the kit-base owner: stdin parse_payload turned unparsable input into an empty payload, so gates would pass (high); repo_fs git_dir_of may accept a folder git does not; paths project_name takes the pointer name unvalidated. Open until that owner reports.

Review findings on bdeea5a5 registry.rs (unreadable registry overwritten, unescaped command in the conflict message, unchecked project name) sent to the kit-store owner. Findings on the shell reader are on KIT-T1528, awaiting Chris.

Chris 2026-12-24, after KIT-D217: "If you need more rounds to prevent bugs down the road, take them now." This lifts the one-round limit Claude had added there: review findings in the port are worked until none that ordinary agent use would hit is left.

Hook wave plan, 2026-12-24. Files two or more hooks share go to four helper crates, one owner each: hook-dispatch-rules, hook-reply-rules, hook-session-rules, hook-file-rules. shell-checks-list goes with hook-core. The ticket and search command-line files (t, q, kit-bug, 65 files) that four hooks import only to file a kit bug are not ported: those hooks start the existing command on that rare path. Then one crate and one agent per hook. First two hooks: query-gate, hand-write-detect. Agents are added as others end, held back by processor load: 50 to 75 percent with 15 agents.

When the deploy is live, called off or put back: send one message to the session groundswell-song-mode-generation. It reports that Chris told it to resume the GrooveGrid work after the deploy, and waits for that message as its start signal. This replaces point 7 of the deploy conditions above.

kit-broker share 3 (kit-broker/src/builds), scope traced per export: ported batch-refusal (noteBatchRefusal, refusedEarlierInBatch), shim-path (findReal, isShimFolder), build-run (findReal only; the build command stays JavaScript), broker-hand-edit (handEditWarning). broker-hand-edit and dispatch-broker: the store half left liveLaneOfFile to kit-broker and no share holds that half (brokerConfig, liveLock, liveBroker, blockingLane, liveLaneOfFile), so hand_edit_warning takes it as a function argument; whoever ports that half passes it in. build-tree and build-sweep: not ported, its two imports (receipt, status) are on the hooks list above kit-broker; buildStorageLines belongs beside those twins. Stays JavaScript because no hook runs it: cargo-subs, build-backfill, build-origin, slot-priority, build-slot, build-classify, last-build-kind, extract-align, content-align, build-audit, build-status, build-contention (reached only through the detached-run worker, which hooks never start), build-progress, build-phase, jobs-flags, build-env, cargo-config-jobs, target-owner, manifest-config, test-run-phase, run-waiting and queue-timeout (same worker only), batch-refusal closeBatchRefusals, shim-path depth mark. kit-broker/src/lib.rs still needs the mod lines of the flat share-1 files (config, result, js_value, path_relative, scratch and the rest), which builds/broker_hand_edit uses.

Handoff (kit-base and hook-parity writer). kit-base ported and tested (cargo test -p kit-base: 23 passed); hook-parity compares checks written against hook-core's Check trait (cargo test -p hook-parity: 6 passed). parse_payload in kit-base returns Result since 3ae751c3 (NoInput or Unparsable). hook-core's Payload::parse still uses serde_json, so it refuses input JSON.parse accepts (lone surrogate, out-of-range number, nesting past 128): it should call kit_base::jsjson::parse. Answer-to-(status, stdout, stderr) rendering lives in hook-parity/src/rust_side.rs and belongs in hook-core once written. The stand-ins in hook-parity/tests/checks are no ports. The 7 + 13 shell-check cases of shell-checks-parity(-refused) are not run: they need the shell hooks in Rust.

Review findings on 8d13d54f (git calls on repo config, roster paths, transcript paths, framework store by folder name, write policy path forms) sent to the kit-store owner, sorted by what ordinary use can hit.

First hand-off to Chris planned as a thin slice: a separate session on a scratch plugin folder where one event or tool is answered by the Rust service and the rest by the old launcher. The core owner names the hooks it needs, those are ported first. Review findings on 44ef8466 (failed git read as nothing changed, cache written in place) sent to the dispatch share owner.

Share kit-broker 2 (slots): hooks/lib/build-write-hold.mjs needs hooks/lib/unreachable-source.mjs, a hooks-share file above kit-broker, so the Rust twin takes the check as an argument (HoldContext.unreachable). Hand-rolled in slots for want of a reachable function: SHA-1 (kit-broker has no sha1 dependency; add sha1 = "0.10" to kit-broker/Cargo.toml and drop slots/sha1_hex.rs) and toISOString/Date.parse (kit-store's js module is private; move to kit-base and drop slots/iso_time.rs). Staying JavaScript, nothing hook-reached: children, run-pulsing, slot-order, build-grant, build-width, build-wait-reason, build-window-gate, config-schema, job-commands.

Thin slice, hook list settled 2026-12-24 (hook-core owner). (1) SubagentStart: `subagent-gate-guide.mjs` is its one wired hook, no rider, 30 lines. (2) PreToolUse on Workflow: `workflow-gate.mjs` is its one wired hook, 49 lines plus lib/workflow-lint.mjs, and it refuses, so the slice also shows a gate. The PostToolUse line that follows every tool stays with the old launcher in the slice. Felt most, but larger, and next: that every-tool line = broken-crate-notice, web-ui-ensure, asked-capture (the two riders follow it). Nothing of hook-core step 2 is written yet; next in it: Payload::parse on kit_base::stdin::parse_payload (KIT-T2291), the rendering of an Answer moved from hook-parity/src/rust_side.rs into hook-core with checkFault's texts, then the wiring table, runner, service and module for these two events.

Hook count corrected: 85, not 74. The first map read hooks.json only and missed the 11 riders of hooks/lib/riders.mjs, 19 files and 937 lines that no port list held. Shared rider files go to hook-reply-rules (group G44), riders.mjs to hook-core, each rider gets its own crate. First slice for Chris: the SubagentStart event (subagent-gate-guide) and the Workflow tool (workflow-gate). Batch after it: the line after every tool (broken-crate-notice, web-ui-ensure, asked-capture).

kit-store share 3 (frameworks): pendingHandWrites of hooks/lib/hand-writes.mjs takes the shell half (snapshot comparison, content hash, source test, identical renames) as the ShellTree trait in frameworks/hand_writes/pending.rs; the kit-shell or hook layer implements it. new_ignored_sources takes SourceTests the same way. q-model.mjs and q-project.mjs are not ported: q-model opens no database; hooks reach it only through scripts/q-lib.mjs, which hooks/lib/orient/work.mjs imports for the open, trail and mentions queries (and governing). Porting that orientation section needs a SQLite reader (rusqlite with bundled FTS5, read-only open, busy_timeout, stale check then hydrate) or the markdown scan of q-fallback.mjs; no file of that chain is on a port list seen by this share.

Porter kit-store share 2 (tickets/): hooks/lib.mjs is a re-export barrel and has no Rust twin. Left in JavaScript because no hook reaches them: id-utils nextId and nextReminderId, dispatch-ladder resolveJob, freshnessWarning and the command line. check-fault-file.mjs stays JavaScript: check_fault spawns it to file tickets. No file needs a lower crate or a hook.

Handoff, kit-broker share 1 (bfbf61ef, d7152e1b): src/lib.rs still needs these lines once its holder commits it: pub mod alias; broker_calls; build_budget; build_globs; build_output; build_probes; build_scripts; build_wrap; cargo_lock; config; config_yaml; finished_log; gate_check; glob; jobs; js_value; lock; no_remote; path_relative; pipeline_config; red_run; result; and #[cfg(test)] mod scratch; (one pub mod line per name). Then cargo test -p kit-broker -j 2. split_git_calls takes the git-call counter as a closure until kit-shell ports git-calls.mjs. path_relative belongs in kit-base::jspath.

Porter kit-store share 5 (src/questions). Needs: (a) legacy-paths is NOT ported: it needs toPath from kit-shell's shell_segments, a crate below kit-store, so it moves to kit-shell. (b) summary_drafts::entry_name is todo!() (draft_summary panics): add sha2 = "0.10" beside the sha1 line in rust/crates/kit-store/Cargo.toml. (c) q_framework::search_scopes is not ported: it needs q-model (share 3); no hook reaches it (orient queries open, trail, mentions, governing only). (d) agent_format::format_agent_line calls dispatch::agent_context::waste_flag (share 4), untested here. (e) runtime_publish_guard::sweep_scratch takes an is_alive function: pid liveness exists in no Rust crate yet. Stays JavaScript (command-line only): cli-help, decision-amends, code-index-source, t/ticket-file, and the write halves of red-by-design, uat-day, summary-drafts, runtime-publish-guard, question resolve.

hook-subagent-gate-guide written (rust/crates/hook-subagent-gate-guide), not yet compiled. Needs from the owner of rust/crates/kit-broker/src/lib.rs: 'pub mod build_wrap;' plus the share 1 modules it stands on ('pub mod broker_calls;' 'pub mod build_scripts;' and what those use) - the committed files are not declared. Also seen: cargo check fails in kit-shell/src/judges/live_writers.rs:110 (no field holder on &Vec<Overlap>), another writer's file.

Porter kit-store share 4 (dispatch/): needs from higher crates, passed in as typed function arguments so far (move down or keep, store owner's call): collapseRepeats (scripts/broker) for context_breakdown; ticketNotes (scripts/broker/red-run) for ticket_store and agent_context; shimmedCommand (build-wrap) for agent_gate_guide; authoredByOther (kit-script-writes) and contentHashOf (shell-snapshot) for session_overlap and live_claims. Left for kit-broker: brokerConfig, liveBroker, blockingLane, liveLaneOfFile of hooks/dispatch-broker.mjs (declaredPaths, the message and the check id are ported). JavaScript only, no hook reaches it: extractSymbols, langsOfToken, CLASSIFY_STAMP, summarizeOutcomes.

Handoff, porter kit-store share 2 (2026-12-24): all files are written and uncommitted: rust/crates/kit-store/src/tickets/ and src/tool_writes.rs. 12 tickets:: tests passed, the JavaScript comparison among them, before id_utils.rs and tool_writes.rs were split (id_checks.rs, tool_text.rs) and read_ladder was added. Not rerun since: src/agent_claims.rs:109 (another writer's file, Holders.dir wants String, gets PathBuf) stops the crate compiling. Once it is fixed: cargo test -p kit-store -j 2 --manifest-path D:/dev/claude-kit/rust/Cargo.toml --lib -- tickets:: then commit those paths citing this ticket. Other shares already import these modules.

hook-hand-write-detect porter: needs from other shares. (1) kit-broker/src/lib.rs must declare build_output and path_relative (pub mod build_output; mod path_relative;): the twin exists but is not exported, and the hand-write check imports BuildOutputJudge. (2) shell_snapshot OutputJudge is higher-ranked over the marker test, so one build-output judge cannot be kept across paths as the JavaScript keeps it: one extra git ls-files per changed file under a marked build tree. (3) kit-base's runner has no time limit and no stdin.

Review findings on 1d7560e8 sent to the questions share owner: runtime_publish_guard matches a folder as plain text when it stops processes (abc also matches abc1), path inside script text, network paths in a tree tag. The JavaScript twin should be checked for the first one before the next publish.

Handoff (kit-broker share 3): committed and green: builds/shim_path + build_run (83e6448f, 4 tests incl. JavaScript agreement) and builds/broker_hand_edit (3ccb3cc2, 3 tests incl. the JavaScript's warning text), both run in a scratch crate over the real sources. Not committed, not yet run: builds/mod.rs, builds/batch_refusal.rs, builds/batch_refusal_tests.rs (they need kit-shell to compile through slots; it did not at the time). Run: cargo test -p kit-broker -j 2 --manifest-path D:/dev/claude-kit/rust/Cargo.toml builds:: then commit those three files. No todo!() in builds/.

Handoff (hook-license-guard porter): rust/crates/hook-license-guard written, uncommitted, compile and tests not verified yet. Next, one call each: cargo test -p hook-license-guard -j 2 --no-run; then --test license_guard; --test parity; the_real_lookups_answer with -- --ignored (network). First run failed in hook-core/src/run.rs:123 (NotAnswered, another writer). Then commit the crate folder only (no Cargo.lock).

Follow-ups: the broker half of dispatch-broker, the files hooks reach only by await import(), and build-tree with its two build-sweep files go to the broker builds owner. The process-stopping match in scripts/runtime-publish-guard.mjs is being fixed in the JavaScript too, before the publish, by the questions share owner.

Handoff, hook-subagent-gate-guide: written, NOT compiled, NOT tested, NOT committed. Files under rust/crates/hook-subagent-gate-guide: Cargo.toml, src/lib.rs, src/build_line.rs, tests/subagent_gate_guide.rs. Blocker 1: kit-shell/src/judges/live_writers.rs:110 error E0609 no field 'holder' on &Vec<Overlap> (hook-session-rules now depends on kit-shell and kit-broker). Blocker 2, next: rust/crates/kit-broker/src/lib.rs needs 'pub mod build_wrap;' plus the modules it stands on (broker_calls, build_scripts). When both clear: cargo test -p hook-subagent-gate-guide -j 2 --manifest-path D:/dev/claude-kit/rust/Cargo.toml (7 tests wait), then commit those four files, never Cargo.lock. The JavaScript assertions that feed the stated prefix into build-wrap and claims-release-gate belong to those hooks. One git start per adopted call (ls-files for a tracked Cargo.toml), not droppable without reading the index; kit_base::exec::git has no time limit.

kit-base now holds the two helpers written several times above it; callers move when their owners choose. Runner: kit_base::runner::run_program(&Program { program, args, cwd, env, stdin: Option<&[u8]>, limit_ms: Option<u64> }) -> Ran { ending: Ending::Exited(Option<i32>) | TimedOut | NotStarted(io::ErrorKind), stdout: Vec<u8>, stderr: Vec<u8> }, Ran::succeeded(). On the limit it stops the child and its children (taskkill /T on Windows, the process group on Unix); on Windows a grandchild whose parent already exited survives, the call still returns TimedOut. ISO time: kit_base::iso_time::iso_string(ms: i64) -> String and date_parse(text, utc_offset_secs: i32) -> Option<i64>, both checked against node. Three parsers existed and differ on a time with no zone: broker's iso_time answers None, kit-store tickets/js_text reads UTC, kit-store js reads local (as node does, and as the new one does; pass 0 for UTC). Not built on Unix.

Handoff (hook-hand-write-detect porter, 2026-12-24). State: all sources and tests written under rust/crates/hook-hand-write-detect (untracked, NOT committed: never compiled past a dependency, no test run). Blocker: kit-shell/src/judges/live_writers.rs:110 error E0609 (overlap.holder on &Vec<Overlap>), another share's file. kit-broker now exports build_output. Next, once kit-shell compiles: cargo check -p hook-hand-write-detect --tests -j 2 --manifest-path D:/dev/claude-kit/rust/Cargo.toml ; then cargo test -p hook-hand-write-detect -j 2 (tests: tests/hand_write.rs, writers.rs, restore.rs, restore fixtures in fixture/mod.rs, parity.rs); fix, then commit the crate's own paths only (no Cargo.lock, no push).

Handoff (hook-query-gate porter): sources and tests of rust/crates/hook-query-gate are written, never compiled or run, not committed. Check: cargo check -p hook-query-gate --all-targets -j 2 --manifest-path D:/dev/claude-kit/rust/Cargo.toml. First attempt stopped on another porter's untracked kit-shell/src/judges/live_writers.rs:110 (no field holder); a second run was still going at this note.

hook-session-rules (2026-12-24, G3 G4 G9 G11 G16 G17 G20 G24 G32 G38). Committed: rule block and blocks-hit (77e4d946). Not ported, no hook reaches them: successor.mjs pendingSuccessors (tests only), rule-block.mjs ruleRecordStep (t.mjs only). Needed from kit-base: a process runner with a time limit and an output cap; exec has none, so the git calls of safe_git and the process-list calls of process_tree and orphan_verify run unbounded where the JavaScript stops them at 30 s, 40 s and 15 s. Two process-list readers stay two, as in JavaScript (process_tree::process_table, orphan_verify::os_processes). The crate compiles only when kit-store, kit-shell and kit-broker do.

Handoff, kit-broker share 1 (244c6b77): lib.rs working tree declares all modules; HEAD declares share 1 only. Commit the pub mod builds; and pub mod slots; lines together with share 3's builds/mod.rs. Open: cargo check -p kit-broker -j 2 --manifest-path D:/dev/claude-kit/rust/Cargo.toml has not passed in the tree (other shares mid-edit; last call was still waiting at 170 s), then cargo test -p kit-broker -j 2. builds/batch_refusal.rs live() deletes a marker it cannot parse, a half-written one included.

kit-store share 1: the 21 files are ported into rust/crates/kit-store/src (flat); none moved down to another crate. Holes closed in the Rust only, listed in rust/crates/kit-store/tests/differences.json, tested in tests/holes.rs. Includes KIT-T2298 (false usage-limit kill: the last transcript entry was an edit result carrying agent_reconcile source, so the limit pattern matched its own text; dead by usage limit now needs the harness's own rate_limit API error entry as the last line). The JavaScript reader still has that fault. Git runner home: the hardened command is in kit-store git_state; hook-session-rules has its own safe-git twin above it, so kit-base is the right shared home (not moved). Callers: Reconcile.release now takes the trees to release (Holders::release_agent_in), and subagent_transcript::claude_home returns ClaudeDirs.

Handoff, kit-store share 3 (frameworks): landed 0b57c29e, 21 module tests pass. One proof step is still queued: run-20261224201429-fhkb (output target/fw3-back-7qk2mz.txt; read with: builds --result run-20261224201429-fhkb) has the JavaScript read back the hand-write, turn-write, session-write, block-once and runtime-mark files the Rust writes. When it has ended, delete the temporary untracked file rust/crates/kit-store/tests/zz_fw3_readback.rs (it needs FW3_SCRIPT and fails without it).

hook-reply-rules (G6, G8, G13, G18, G28, G34, G37, G43, G44): signatures 042bc50a, bodies written; JavaScript comparison of 3645 hook-test texts matched on every field. hooks/lib/asked-store.mjs (used by asked-capture, asked-gate, housekeeping) is in no group and no library share: it needs an owner; asked_scan takes its add as a closure until then. The JavaScript-pattern translation in kit-store/src/js.rs is private, so hook-reply-rules holds its own; one public home in kit-base would remove the copies.

Handoff update (hook-hand-write-detect): kit-shell now compiles. The last completed check of the crate (after its last edit) stopped in kit-broker: E0432 unresolved super::dispatch_broker at src/builds/broker_hand_edit.rs:16 (another writer mid-edit). The crate's own code has still never been compiled. Resume with the commands in the Handoff above; run them in the background from the main thread, a cold check plus folder locks outlasts 170 s.

Share kit-broker-3, follow-up. Ported into rust/crates/kit-broker/src/builds: dispatch_broker (broker half of hooks/dispatch-broker.mjs; declared paths and refusal text stay in kit-store), detached_run (locate_run only), health_read, summary (no_daemon_block, broker_lines) with control, preimage, live_patch, diagnose, deferred, queue_age, stats, metrics as far as summary reaches, pin_scope (changed_crates, submodule_crates), build_tree with build-sweep receipt, status, storage_config, drives, ledger, schedule. The housekeeping hook will use build_tree::build_storage_lines from kit-broker builds. Closed in the Rust: a hand-edit warning was lost when the broker config was refused (builds/differences.json; hook-parity does not read that file yet). await import() targets in hooks that no port-*.txt names, besides the four ported here: scripts/{publish-followup, coordination-model, dispatch-report, devices, concern-check, index-tickets, composed-claude, context-budget}.mjs, hooks/lib/{directive, staged-provenance, crate-coverage, shared-run/run-shared, refused-call, hand-write-timeout}.mjs, hooks/orient-unbounded.mjs. Matched by file name, so a listed namesake would hide one.

  C:/Users/Chris Sparks/AppData/Local/Temp/claude/4770acc3d7bcc157/4bef4a9a-f3e2-4c80-ad23-e818167bb37e/scratchpad/notes-file-rules-fr9q4m.md: lines 1-9 of 9
1  Handoff (hook-file-rules, commit d54cd450): all 15 files of groups G5, G7, G12, G14, G15, G21, G23, G27, G29, G30, G33, G35 are ported; `cargo check -p hook-file-rules` passes. Tests are written and NOT yet seen: run run-20261224202429-helg (`cargo test -p hook-file-rules -j 2 --no-fail-fast`, output D:/dev/claude-kit/target/hook-file-rules-test.txt), read with `builds --result run-20261224202429-helg`. It holds the JavaScript comparison (tests/compare.rs + compare.mjs). Then: fix failures, commit, add compare cases for the doc-tree index, the marker file read back by the JavaScript and sort order.
2  
3  For other porters:
4  - branch-guard: `branch_ops::Lookups` has `is_remote_only` (a checkout of a name only a remote has creates a branch). The JavaScript hook's own `git` match misses `timeout 5 git switch x` and `sudo git ...`: close it there.
5  - workspace-crate-guard (KIT-T2295): call `crate_folder_gate::crate_batch(written, crate_dir)`; `InProgress` says "write src/lib.rs as the next call", `LeftBroken` keeps the full warning; both still report. lib.rs-before-Cargo.toml is impossible: the folder gate refuses it.
6  - python-stdin: `is_store_python` reads PATH; no `where` process.
7  - doc tree lint and command line, and the `builds` broken-crate listing, stay JavaScript.
8  
9  Ticket lines (shapes no agent is expected to write, not closed): `git symbolic-ref HEAD refs/heads/x`, `git update-ref refs/heads/x`, `git checkout -`, `git --config-env x=y switch z`; `find . -delete`, `xargs rm`, `pushd`/`Set-Location` not followed by tree-delete.

Handoff a63be21dd3af0ee35 (kit-store share 4). Jobs: run-20261224213755-b9o8 (lib tests of the share, output target/kit-store-share4-test.txt). State: all 22 files ported and committed at 3e3239c3; a second round is edited, not yet tested or committed (dispatch/gate_jobs reuses tickets::dispatch_ladder::read_ladder, shared thousands/PERCENT, unlistable inbox counts, failing-case tests for holder registry and capability table). Next: builds --result run-20261224213755-b9o8, then commit the share's paths. Files: rust/crates/kit-store/src/dispatch.

hook-file-rules update: the earlier Handoff is done (d54cd450, 0cc1a489, 9305c27d; 37 unit + 2 comparisons passed). Added tests (git fixture, left-broken note, culprits, unsplittable delete line; comparison reads DIFFERENCES.md and templated command strings) are uncommitted until run run-20261224214801-p8c1 (builds --result; CARGO_TARGET_DIR rust/target/lane-file-rules) is seen green.

kit-broker builds, review fixes after 7daa9abb (all six verified in the code): a record's log is read only under the target folder and capped; .gitmodules paths that leave the checkout are skipped; the last-seen stamp empties nothing and follows no link; an odd lane name suggests no command and the paths are quoted; batch markers are written by rename and a fresh unreadable one is kept; health text is one capped line per field and ten entries. Entries in builds/differences.json. Copies replaced: kit_base runner and iso_time, kit_store hash_of (sha1 crate); slots/sha1_hex.rs and spawn.rs removed; slots/iso_time.rs is a re-export because hook-session-rules imports it. kit-broker's own sha1 dependency in Cargo.toml is now unused. Left for a ticket: summary.rs and deferred.rs still print other file fields (inflight id, landed ticket, live-patch fields, test names) unfiltered.

Helpers in kit-base for owners to switch to: exec::git/git_try now end at GIT_LIMIT_MS (15 s), git_try_within(args,cwd,env,limit_ms); jstext::SPACE_CLASS is JavaScript's \s; jspath::relative(style,from,to) is path.relative. Hand-spelled space classes: kit-shell/src/js.rs:9, kit-store/src/js.rs:8, kit-store/src/tickets/js_text.rs:10, kit-store/src/dispatch/mod.rs:35, hook-dispatch-rules/src/js.rs:7, hook-reply-rules/src/js.rs:6, hook-session-rules/src/lib.rs:28, hook-license-guard/src/packages.rs:9, hook-workflow-gate/src/workflow_lint.rs:16, kit-broker/src/builds/metrics.rs:28, hook-file-rules/src/doc_tree.rs:242-243 (a subset). Local copies of path.relative: kit-broker/src/path_relative.rs, kit-shell/src/inert/guard.rs:19. Each hook crate builds in its own folder: CARGO_TARGET_DIR=rust/target/lane-<crate>.

Files the hooks load by await import() that no port list names (kit-broker porter, 2026-12-24): scripts/ publish-followup, coordination-model, dispatch-report, devices, concern-check, index-tickets, composed-claude, context-budget; hooks/lib/ directive, staged-provenance, crate-coverage, shared-run/run-shared, refused-call, hand-write-timeout; hooks/orient-unbounded.mjs. The hook that loads one owns its twin. Open: summary.rs and deferred.rs in kit-broker print other file text unfiltered (in-flight job id, landed ticket, live-patch fields, test names).

kit-shell targets, shapes left open after the review fixes (none an agent is likely to write): a shortened --force on git checkout, rm, switch passes; an apostrophe in a bash comment that survives segmenting makes a later bare arrow read as quoted; a glob patch operand (git am patches/*.patch) is refused as unreadable; code_fed_hits, written_script_hits and git_inner_hits have no direct comparison with their JavaScript; git-discards.mjs looks JUDGES up on a plain object, so 'git constructor' throws; copy-variable.mjs throws when the assigning segment is last.

hook-reply-rules e0759135 (cargo test -p hook-reply-rules: 7 passed): git failures and timeouts in isPushed and commitState read as not pushed. JavaScript fault, not changed: hooks/lib/landed-commits.mjs isPushed and commitState read a failed git call as pushed. The two entries are in rust/crates/hook-reply-rules/tests/differences.json; hook-parity does not read that file, so the land-alert and receipt-note ports list them in hook-parity/differences.json. The crate now takes the space class and the time readers from kit-base; its pattern translation is still its own copy.

hooks/lib/asked-store.mjs, asked-page.mjs, web-ui.mjs and vite-dev.mjs have no Rust twin and sit in no group (port-hooks.txt books them to housekeeping.mjs alone, riders uncounted). web-ui-ensure imports web-ui and vite-dev; asked-capture imports asked-store, asked-page and web-ui (asked-page imports vite-dev); asked-gate imports asked-store and asked-page; housekeeping imports asked-store and asked-page. They need one shared helper crate with a named owner before hook-web-ui-ensure and hook-asked-capture can be written.

Handoff aef930e5a4f783629 (hook-dispatch-rules)
- State: source committed in 8365ed8f (cargo check clean then). Uncommitted and NOT yet compiled: context.rs, capability_stale.rs, model_lineup.rs, dispatch_difficulty.rs, dispatch_escalation.rs, dispatch_label.rs, dispatch_prior_work.rs (comment only), DIFFERENCES.md, tests/ (never run). Blocked by other writers: kit-shell left mid-split (agents a33a15db448da34bc and a274da5971ccb8b66).
- live_roster.rs holds an uncommitted line of agent acf073adcac9543f8 (update_agent takes env); it belongs with their kit-store commit. Do not stage it with these files.
- Signature changes the hooks must follow: stale_block, escalation_block, difficulty_check, label_problems return io::Result and an Err must refuse; capability_status returns io::Result.
- Next, from rust/ with CARGO_TARGET_DIR=D:/dev/claude-kit/rust/target/lane-dispatch-rules, one call each: cargo check -p hook-dispatch-rules -j 3; cargo test -p hook-dispatch-rules --tests -j 3 --no-run; then --test store, --test blocks, --test parity. Fix causes, commit by file name.

Handoff, kit-broker builds: the three follow-ups on c314dc30 are written and tested (30 passed) but NOT committed: they import kit_base::local_path, still uncommitted (writer acf073adcac9543f8). Once it is committed: git add rust/crates/kit-broker/src/builds, then git commit -F <session scratchpad>/commit-KIT-T2283-t2m6vq.txt -- rust/crates/kit-broker/src/builds and this ticket file.

kit-broker builds: the Handoff above is closed; local_path landed (7fcec125), the shared tree compiles and builds:: passes 30.

## History
- [2026-12-24 17:39] (created) feature — Persistent hook service: Claude Code starts no process for a hook event, one resident local service answers it
- [2026-12-24 17:58] (landed) ec782314 Rust workspace for the hook system: four library crates and the port rules (implements KIT-T2283)
- [2026-12-24 18:42] (landed) 55213c7d Port the hooks' base layer to kit-base: paths, files, processes, time, session identity (implements KIT-T2283)
- [2026-12-24 18:43] (status) todo → doing
- [2026-12-24 18:47] (landed) 9a5a0abd Add the empty hook-core crate so the workspace loads (implements KIT-T2283; [no-test: manifest and a doc line only])
- [2026-12-24 18:48] (landed) bdeea5a5 Public signatures of kit-store, with registry, turn state, hook limits and the checkout test ported (implements KIT-T228
- [2026-12-24 18:50] (landed) bdbee99a kit-shell module layout, one folder per port share (implements KIT-T2283; [no-test: module lines and doc lines only])
- [2026-12-24 18:50] (landed) 3ae751c3 Read the hook payload as JSON.parse does, tell unreadable input from none, and test kit-base (implements KIT-T2283; carg
- [2026-12-24 18:51] (landed) 0aea1dba Registry and checkout holder ported; the registry is never written over when it cannot be read, and is replaced by renam
- [2026-12-24 18:55] (landed) 788e4d8b kit-shell share 1: the shell lexer, segments and command readers in Rust (implements KIT-T2283)
- [2026-12-24 18:58] (landed) 0eea3954 Parity tool: run a JavaScript hook and its Rust check in throwaway fixtures and print the first difference (implements K
- [2026-12-24 19:00] (landed) 9fe45161 hook-core: the types a ported hook is written against, with one worked example (implements KIT-T2283)
- [2026-12-24 19:13] (landed) fd69597f Parity tool: compare checks written against hook-core, with a case that adds context (implements KIT-T2283; cargo test -
- [2026-12-24 19:16] (landed) 8d13d54f Port share 1 of kit-store: config, exclusions, registry neighbours, state scans, transcripts, difficulty (implements KIT
- [2026-12-24 19:17] (landed) 44ef8466 Port the dispatch share of kit-store: signatures and the parts that need no other share (implements KIT-T2283)
- [2026-12-24 19:17] (landed) 7dd79cde Refuse a payload that is no JSON object, list markdown files in node's order and measure the two kept faults (implements
- [2026-12-24 19:26] (landed) bfbf61ef kit-broker share 1: config, globs, lock, output judge, queue readers and the shim command in Rust (implements KIT-T2283)
- [2026-12-24 19:30] (landed) 5587addd Close two holes in the Rust: a .git that git refuses is no repo, and a project pointer name is one plain component (impl
- [2026-12-24 19:36] (landed) 83e6448f Port the hooks' reach into the build shims: find the real tool outside the shim folders (implements KIT-T2283; 4 tests,
- [2026-12-24 19:44] (landed) 042bc50a Public signatures of hook-reply-rules: the reading of closing replies, landed commits and recorded questions (implements
- [2026-12-24 19:45] (landed) 77e4d946 hook-session-rules: the standing-rules block and the blocks-hit readers in Rust (implements KIT-T2283; cargo test -p hoo
- [2026-12-24 19:47] (landed) d0c9a59b kit-broker share 2: build slots, cargo scope, write windows and the write hold in Rust (implements KIT-T2283; 11 slots t
- [2026-12-24 19:49] (landed) ef002a6a kit-broker share 1: match JavaScript's white space in the alias, lock and finished-log patterns (implements KIT-T2283)
- [2026-12-24 19:50] (landed) 3ccb3cc2 Port the hand-edit warning for a live broker lane, the lane lookup passed in by its caller (implements KIT-T2283; 3 test
- [2026-12-24 19:51] (landed) 1d7560e8 Port the question, summary, hand-off and shell-record hooks to kit-store (implements KIT-T2283)
- [2026-12-24 19:51] (landed) c44fec51 Port the workflow label gate to Rust, and read code inside ${} and past regex literals (implements KIT-T2283; cargo test
- [2026-12-24 20:00] (landed) b106df9f kit-shell share 2: the readers of harmless command text in Rust (implements KIT-T2283, KIT-D217)
- [2026-12-24 20:02] (landed) 874faf7e kit-store share 2: ticket ids and text, agent roster, model tags and the tool-write ledger in Rust (implements KIT-T2283
- [2026-12-24 20:05] (landed) 84f445ad hook-core answers an event: wiring table, riders, runner, records, merge and one rendering of an answer (implements KIT-
- [2026-12-24 20:06] (landed) d97d6e06 The publish guard stops only the processes of the folder itself, and passes no path into script text (implements KIT-T22
- [2026-12-24 20:08] (landed) 696d80d7 One home in kit-base for the time-limited program runner and ISO time (implements KIT-T2283; cargo test -p kit-base --te
- [2026-12-24 20:13] (landed) 244c6b77 kit-broker: declare share 1's modules and add sha1 (implements KIT-T2283)
- [2026-12-24 20:20] (landed) eec1ccfe kit-shell share 2: a test-runner reporter or global setup file is a loaded module (implements KIT-T2283, KIT-D217)
- [2026-12-24 20:21] (landed) 4e686105 kit-shell share 5: the shell gate judges in Rust (implements KIT-T2283)
- [2026-12-24 20:21] (landed) e74e1eb9 kit-broker slots: no command for a shell-read name, fresh torn records held, CRLF includes, no prototype flags (implemen
- [2026-12-24 20:22] (landed) 9256b5c4 kit-broker slots: no command for a shell-read name, fresh torn records held, CRLF includes, no prototype flags (implemen
- [2026-12-24 20:24] (landed) d54cd450 hook-file-rules: the file and command rules several hooks share, in Rust (implements KIT-T2283)
- [2026-12-24 20:25] (landed) 27937bfc kit-shell share 4: the shell write scan and its readers in Rust (implements KIT-T2283, KIT-T2286)
- [2026-12-24 20:25] (landed) ee082446 hook-reply-rules ported: closing replies, landed commits, recorded questions and the gate records, compared with the Jav
- [2026-12-24 20:25] (landed) 78d5da6c kit-broker slots: give the half-written record age its reason without an unsourced figure (implements KIT-T2283)
- [2026-12-24 20:29] (landed) 3e3239c3 Fill the dispatch share of kit-store and keep claims when a read fails (implements KIT-T2283)
- [2026-12-24 20:29] (landed) 9b0fca10 Close the holes found in the review of the question and shell-record port (implements KIT-T2283, KIT-T2299)
- [2026-12-24 20:31] (landed) 0cc1a489 hook-file-rules: keep the JavaScript's refusal text for a tracked checkout; find a delete inside braces (implements KIT-
- [2026-12-24 21:34] (landed) c98e3ccf kit-shell share 1: read more of a shell line than the JavaScript does, so less gets past (implements KIT-T2283, KIT-T152
- [2026-12-24 21:34] (landed) ff94e47a kit-shell targets: the functions that name what a command writes or discards, in Rust (implements KIT-T2283)
- [2026-12-24 21:34] (landed) 637ac835 Workflow label gate: lint the script file too, ask for the call's own keys, see past comments and report what never clos
- [2026-12-24 21:35] (landed) 89e8c189 Close the holes found in kit-store share 1 and stop the false usage-limit kill (implements KIT-T2283, KIT-T2298)
- [2026-12-24 21:36] (landed) 7daa9abb kit-broker builds: the broker's hook-reached reads in Rust (implements KIT-T2283)
- [2026-12-24 21:36] (landed) f207a0ab Publish guard sibling-folder fix goes to review (implements KIT-T2299, KIT-T2283)
- [2026-12-24 21:37] (landed) 8365ed8f Add hook-dispatch-rules: the dispatch, question and gate-protocol rules in Rust (implements KIT-T2283)
- [2026-12-24 21:39] (landed) 9305c27d hook-file-rules: compare the reading functions and written files with the JavaScript (implements KIT-T2283)
- [2026-12-24 21:40] (landed) 74191e47 Parity tool: a list of deliberate differences, the shell hooks' ready cases and cases from transcripts (implements KIT-T
- [2026-12-24 21:43] (landed) 019f691d kit-base: git calls end at a time limit, one home for JavaScript's space class and path.relative (implements KIT-T2283;
- [2026-12-24 21:44] (landed) c8d29607 Close the review findings on the share 1 fixes (implements KIT-T2283, KIT-D217)
- [2026-12-24 21:46] (landed) 397ece8f Name a kept questionnaire summary by its SHA-256, so a hook reads it back (implements KIT-T2283)
- [2026-12-24 21:49] (landed) b07f87a5 Close the last failed-read holes in the dispatch share (implements KIT-T2283)
- [2026-12-24 21:59] (landed) fae2c24b Parity tool: keep only transcript calls proved to stay in the fixture, and compare a port's own cases in one call (imple
- [2026-12-24 22:01] (landed) 39c7826d hook-service and its in-process module answer SubagentStart and Workflow end to end (implements KIT-T2283, KIT-D217)
- [2026-12-24 22:02] (landed) f6d592aa Give "no claim registry yet means no claims" its home in the holder registry (implements KIT-T2283)
- [2026-12-24 22:12] (landed) 7a017d25 kit-shell share 1: close six review findings in the shell-line readers (implements KIT-T2283, KIT-T1528, KIT-D217)
- [2026-12-24 22:18] (landed) c314dc30 kit-broker: close six review findings and drop the crate's own copies (implements KIT-T2283, KIT-D217)
- [2026-12-24 22:26] (landed) 084cc278 kit-shell judges: stricter than the JavaScript where review found holes (implements KIT-T2283, KIT-D217)
- [2026-12-24 22:29] (landed) e0759135 hook-reply-rules: a failed git read claims nothing pushed; use kit-base's time and space readers (implements KIT-T2283,
- [2026-12-24 22:39] (landed) d6353439 kit-base: every started program has a time limit that ends its whole tree; workflow gate uses the shared space class (im
- [2026-12-24 22:41] (landed) 37f422e4 kit-shell targets: close ten review findings, stricter than the JavaScript (implements KIT-T2283, KIT-D217)
- [2026-12-24 22:44] (landed) 22dac244 Port the query gate to Rust (implements KIT-T2283; 572 payloads, 0 apart from the JavaScript) [tested: hook-query-gate]
- [2026-12-24 22:49] (landed) d1326d12 kit-shell share 2: close the review findings in the readers of harmless command text (implements KIT-T2283, KIT-D217)
- [2026-12-24 23:00] (landed) 6d6065cd Parity tool: a transcript command is kept only when every word has one plain shape (implements KIT-T2283; cargo test -p 
