---
id: KIT-T2606
title: process failure (marblequest, agent a6e0a786, 2026-12-29 14:20): handed back work on two game crates without a compile check after its…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: [KIT-T2607]
files: []
supersedes:
superseded_by:
created: 2026-12-29T20:18:44Z
updated: 2026-12-29T21:12:53Z
---

## Description
process failure (marblequest, agent a6e0a786, 2026-12-29 14:20): handed back work on two game crates without a compile check after its last edits; the end-of-run check stopped it. Root cause: with a full build queue a cargo check cannot finish inside one foreground call, so an agent has no way to satisfy crate-check at the end of its run except a check that may be cut off. Wanted: crate-check accepts a queued check that outlives the agent, or a later shared build that covers the crate, and records its result on the agent's work

kit-bug-shape: cap:bug:process-failure-marblequest-agent-a6e0a786-2026-:d6586554
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Coordinator (2026-12-29): three agents hit crate-check within ten minutes; for two the cause was the brief 'no game build of your own', read as 'no check either'. The fix must also cover that: the block text (or the check) says a cargo check is still wanted when a coordinator runs the shared build, or counts that shared build. Close KIT-T2606 and KIT-T2607 together.

Done in 0e80b862 (published). Open: a run that outlives its agent is reported PASSED or FAILED only when the coordinator's next hand-back line is printed; the duration_ms field of a finished call was read from Claude Code's schema text, not observed in a live call.

## History
- [2026-12-29 20:18] (created) bug — process failure (marblequest, agent a6e0a786, 2026-12-29 14:20): handed back work on two game crates without a compile check after its…
- [2026-12-29 21:10] (landed) 0e80b862 A later passed check by any writer covers an edit, and a build left running is reported when it ends (implements KIT-T26
- [2026-12-29 21:12] (status) todo → review
