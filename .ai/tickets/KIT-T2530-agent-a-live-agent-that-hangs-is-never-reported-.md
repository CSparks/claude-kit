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

## History
- [2026-12-29 04:22] (created) bug — [agent] A live agent that hangs is never reported: on 2026-12-28 two agents of session bd9db1e2 (a851f16a2bd348fa3, ae28e3588966cbcff)…
