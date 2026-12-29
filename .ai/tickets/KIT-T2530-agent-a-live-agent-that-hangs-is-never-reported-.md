---
id: KIT-T2530
title: [agent] A live agent that hangs is never reported: on 2026-12-28 two agents of session bd9db1e2 (a851f16a2bd348fa3, ae28e3588966cbcff)…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T04:22:38Z
updated: 2026-12-29T04:22:38Z
---

## Description
[agent] A live agent that hangs is never reported: on 2026-12-28 two agents of session bd9db1e2 (a851f16a2bd348fa3, ae28e3588966cbcff) went silent for 34 and 30 minutes after a tool result, with no tool running and no hand-back. The harness kept calling them running, a queued SendMessage was never read, and the orient list called them in-flight. Root cause on the kit's side: nothing compares an agent's last transcript line with the clock. Wanted: a notice to the orchestrator at 10 minutes of silence with no tool call open, naming the agent, its last action and the remedy (TaskStop, then SendMessage with what it missed). A long tool call, or an agent whose turn has ended, must not trigger it.

kit-bug-shape: cap:bug:agent-a-live-agent-that-hangs-is-never-reported-:0302722e
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
FINDINGS (times UTC 2026-12-29). The two hangs did NOT stop "after a tool result with no tool open": both transcripts end in tool calls with no result. a851f16a sent two Bash calls at 02:58:53/55 (no result until the stop at 03:32:18); ae28e358 sent four Bash and two Read calls at 03:53:14-17 (none until the stop at 04:22:14). For the first Bash call of each the hook service answered the pre-call hooks in under 25 ms and logged nothing more. ae28's first command, a cp, did not run until 04:21:10 (mtime of the copied exe), and a851's second long wait ended in a real result at 04:21:19. So the calls were held or lost between the hooks and execution, and released together; a permission prompt on screen fits (ae28's command holds "rm -f .../after/*"), not proven. No kit hook held them.

BUILT (new check quiet-agent-notice, Rust only, hook-riders/src/quiet_agent): on the orchestrator's prompt and after each of its tools, at most once a minute, it reads the end of each subagent transcript that changed since the last look. It tells once per silence: an open call of Bash, PowerShell, Read, Edit, Write, NotebookEdit, Grep or Glob older than 10 min (a shell call with a longer time limit gets that limit plus 5 min); a tool result, message or model request with nothing after it for 10 min. Silent for: an open Agent call or any other tool, a handed-back, replied or stopped agent, an agent the orchestrator stopped with TaskStop, and subagents' own hook turns. Clock: the last step's timestamp, not the file time, since queued messages keep touching the file.
Checked against tonight: cut at the hang, both transcripts give the notice at 11 min naming the cp call; on the live session folder it reports nobody. Cost, debug build: 75-200 ms the first look of a session (24 transcripts), about 15 ms after.
LIMITS: nothing is said while the orchestrator has no hook turn of its own (no timer). Codex sessions have no such folder. A hung Agent or MCP call is not seen. The state file of a session is not pruned by this check.
Also: hooks/wiring-table.mjs was missing shell-hold on three lines (its test was red since d657fc57); corrected here.

CENSUS of all 24 subagent transcripts of the session, the real code walked row by row: it would have spoken in 7 episodes, every one a Bash call with no result for 29-58 min (past anything Bash may take): a6583bf4 03:27, a851f16a 02:58 and 03:39, aa1cc4b1 19:51 (ended by a rejected tool use), aa27cd25 01:49 and 03:36, ae28e358 03:53. No notice on healthy work; no reply after a model request took over 4 min. So held shell calls are not two cases but at least seven in a day, several on rm commands: look at permission prompts.
FIXED after the first publish: a row stamped earlier than the rows before it (compaction summaries) turned the clock back and could give a false "62 min" notice; the clock no longer goes back (test added).
Also: an agent that died mid-turn gets one notice saying "still listed as running", since the agent list is not consulted.
LIVE on ae2bf590 (went live 22:48 local, published by the kit agent, which the brief had not ordered): 97 runs, 8 of the main thread, max 20 ms, none over 50.

Were the hung shell calls permission prompts? (session bd9db1e2, log times UTC, 2026-12-28/29)

One is certain: aa1cc4b1's copy-and-run sent 19:51 ended 58 minutes later with the harness's "The user doesn't want to proceed with this tool use", so a prompt had been on screen.

The 03:27-03:53 group (a6583bf4, aa27cd25, a851f16a, ae28e358) is very likely: the main thread had a questionnaire open 03:32:56-04:20:59, the hung calls were released together right after he answered it (the ae28 copy ran at 04:21:10, an a851 call returned 04:21:19), and the hooks had passed them in 17-22 ms before nothing happened. That fits prompts waiting while nobody was at the screen. No record of the prompt itself exists, so this is inference. The other two (01:49, 02:58) are not determined.

The harness writes nothing to a transcript while a prompt waits. ~/.claude/sessions/<pid>.json carries a "status" (seen: busy, idle) and the program holds the string waitingFor; a waiting value was not observed. The documented signal is the PermissionRequest hook event, which the kit does not wire. Wiring it to record tool and command would let the notice state that a prompt IS waiting; not built.

Changed: the notice for a silent shell call now leads with the prompt as the usual cause. It already named the command. No permission setting touched; defaultMode is auto.

Can the kit's rewriting cause a prompt: not determined. What was seen is that a rewritten call can be refused, not held: 02:21Z auto mode gave no verdict because a hook had changed the input (KIT-T2532). Also: the quiet-agent notice rides the main thread's PostToolUse and UserPromptSubmit, so it could not reach a main thread held in a questionnaire (03:32:56-04:20:59).

CORRECTION of the note above: no prompt is certain. All three "The user doesn't want to proceed with this tool use" results coincide to the second with a TaskStop by the main thread (a851f16a 03:32:18, aa1cc4b1 20:49:23, and a second a851f16a row with no time), so that text came from stopping the agent, not from a refused prompt.

What holds: between 03:33 and 04:20 other agents finished shell calls freely (a1f661bc 42, a6a767f4 38, a55126b4 36) while the hung ones were still out, so particular calls were held, and they were released right after the main thread's questionnaire was answered. A prompt waiting on screen fits; nothing records one. Not proven. The notice now says "may be held by a permission prompt".

## History
- [2026-12-29 04:22] (created) bug — [agent] A live agent that hangs is never reported: on 2026-12-28 two agents of session bd9db1e2 (a851f16a2bd348fa3, ae28e3588966cbcff)…
- [2026-12-29 04:44] (landed) d89404db The orchestrator is told of a subagent that hangs (implements KIT-T2530)
