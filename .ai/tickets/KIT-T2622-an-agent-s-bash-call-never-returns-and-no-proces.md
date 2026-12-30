---
id: KIT-T2622
title: An agent's Bash call never returns and no process of it exists: twice on 2026-12-30, agent a2d1d02431c8cde9e (04:50 rm of its probe, about…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-30T10:35:39Z
updated: 2026-12-30T10:35:39Z
---

## Description
An agent's Bash call never returns and no process of it exists: twice on 2026-12-30, agent a2d1d02431c8cde9e (04:50 rm of its probe, about 05:25 q code on target/t120), over 10 min each; the same commands ran in under 1 s for the main thread. Root cause not known; suspect: the call is held before it starts, by a hook that waits on the checks service while the service is swapped or killed (loader tests of KIT-T2574 ran at those times).

kit-bug-shape: cap:bug:an-agent-s-bash-call-never-returns-and-no-proces:a1482763
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
### Where the calls were held (2026-12-30)

Not in a hook. They were held after the checks and before the start, in Claude Code's own permission step. The live service was not waited on.

| call (UTC) | agent | held | live service's own record |
|---|---|---|---|
| 08:30:17 `ls`, `cp` of popin_census.exe, `bash run.sh` | a7c190802fda29062 | 663 s | PreToolUse passed in 15 ms, status 0 |
| 09:50:20 `rm` of the probe, then `builds --run` | a2d1d02431c8cde9e | 690 s | PreToolUse passed in 18 ms, status 0 |
| 10:24:50 `q code`, `builds --ended`, `rm -f` of five programs | a2d1d02431c8cde9e | 647 s | PreToolUse passed in 24 ms, status 0 |

The first is a third case, found by the search.

Evidence:
- `~/.claude/claude-kit-hook-service/times.jsonl` holds the pass of each call; no PostToolUse follows for them.
- It answered 496 and 325 events of all agents during the two later holds.
- `fallbacks.jsonl` was last written 2026-12-25. A client that lost its answer gives up after 300 s and starts a program, which writes a line there. None was written, though each hold was over 640 s.
- Claude Code writes a `permissionDecision` with the results of its calls. About 3,000 of tonight's subagent calls carry one. These three have none and end "User rejected tool use", which is what stopping the agent writes. So the permission step never decided.
- The same step answered `classifier:auto-mode:unavailable` 24 times tonight in these agents.

Not known: whether Claude Code waited for its permission check on the server or showed a question that nobody saw. The transcripts do not say.

Could the loader tests reach the live service? No.
- Each test sets CLAUDE_KIT_HOOK_SERVICE_DIR to its own temp folder; the service, door, restart and real sessions get only that environment. The one door test that takes the variable out sets a home of its own too, and checks that nothing is written there.
- Services take a free port. The door's tests take a free port of their own and never 28457.
- Processes are ended by the id in the test's own lease, never by name.
- Measured: the live service.json kept its time (10:31:01Z) through the runs at about 10:37Z and through the last real-session trial. What did replace the live service tonight was publishing: copies c5f50a62 (folder of 09:52Z), 2c67e63a (10:02Z), b8aa89af (10:31Z). Two of those fall inside holds, both after the held call had already been passed.

Can a hook wait for ever? No, but long: hooks/service-module/client.js allows 30 s for a health answer, 300 s for one event, 600 s for all services together, then 300 s for the program after them. The longest is about 15 minutes, below the 20 Claude Code gives. Nothing was changed.

What helps: a call held over its own `timeout` with a pass in times.jsonl is a permission hold; stop the agent and send the call again.

2026-12-30: not a hook: three calls (08:30:17Z, 09:50:20Z, 10:24:50Z) passed the checks service in 15-24 ms and then have no permission decision; Claude Code's own permission step answered 'unavailable' 24 times tonight. Outside the kit. Way out: stop the agent and send it again after 10 min.

## History
- [2026-12-30 10:35] (created) bug — An agent's Bash call never returns and no process of it exists: twice on 2026-12-30, agent a2d1d02431c8cde9e (04:50 rm of its probe, about…
