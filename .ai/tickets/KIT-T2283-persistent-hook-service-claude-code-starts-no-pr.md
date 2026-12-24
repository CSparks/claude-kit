---
id: KIT-T2283
title: Persistent hook service: Claude Code starts no process for a hook event, one resident local service answers it
type: feature
status: todo
priority: medium
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T17:39:31Z
updated: 2026-12-24T17:39:31Z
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

## History
- [2026-12-24 17:39] (created) feature — Persistent hook service: Claude Code starts no process for a hook event, one resident local service answers it
- [2026-12-24 17:58] (landed) ec782314 Rust workspace for the hook system: four library crates and the port rules (implements KIT-T2283)
