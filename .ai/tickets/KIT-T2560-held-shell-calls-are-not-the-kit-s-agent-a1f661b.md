---
id: KIT-T2560
title: Held shell calls are not the kit's: agent a1f661bc's Bash calls of 2026-12-29 09:05:32Z and 09:54:11Z (copy a test exe, then builds --run)…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T10:09:06Z
updated: 2026-12-29T10:09:06Z
---

## Description
Held shell calls are not the kit's: agent a1f661bc's Bash calls of 2026-12-29 09:05:32Z and 09:54:11Z (copy a test exe, then builds --run) sat until TaskStop though the hook service answered PreToolUse in 15 ms with no refusal, rewrite or text; the harness held them before execution and records nothing about why (follows KIT-T2530)

kit-bug-shape: cap:bug:held-shell-calls-are-not-the-kit-s-agent-a1f661b:e01d1368
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
EVIDENCE (times UTC 2026-12-29; transcript subagents/agent-a1f661bcaeadcf6b5.jsonl of session bd9db1e2; log ~/.claude/claude-kit-hook-service/times.jsonl). Call 1: sent 09:05:32.916, PreToolUse logged 09:05:32.936, 23 checks, whole event 14.9 ms, every check did nothing (no refusal, rewrite or text), none over time, no program started; no result until the coordinator's TaskStop at 09:19:12. Call 2: sent 09:54:11.106, logged 09:54:11.121, same figures, whole event 15.4 ms; TaskStop 10:06:58. Neither ran: slope_live-ways3.exe does not exist and room_live-ways2.exe still carries its 08:42 time. The two q lines calls after call 1 never reached the hooks: the harness runs a response's calls in turn, so they queued behind it. The main thread ran calls freely all the while with no questionnaire open. No fallbacks or failures logged. User settings hold no hooks, no ask and no deny rules; defaultMode auto. CONCLUSION: the kit did not hold these; the harness held them between the hook answer and execution. That it was a permission question is an inference, not shown: no log records one, and the 'user rejected' result text is what TaskStop produces too. Across this session's subagents 12 Bash calls waited over 10 min; those listed run or delete an .exe under target or a script. Copy-an-exe-then-run-the-copy: 4 held, 6 ran, so the shape alone does not decide it. Nothing changed: no permission setting, no rule. To prove it next time (not built, coordinator's choice): a record-only PermissionRequest hook that writes tool, command and time and answers nothing.

## History
- [2026-12-29 10:09] (created) bug — Held shell calls are not the kit's: agent a1f661bc's Bash calls of 2026-12-29 09:05:32Z and 09:54:11Z (copy a test exe, then builds --run)…
