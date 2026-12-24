---
id: KIT-T1944
title: Process failure: coordinator sent a sectioned interim reply with headings whose first line did not answer the maintainer's question…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-15T03:27:39Z
updated: 2026-12-15T04:38:53Z
---

## Description
Process failure: coordinator sent a sectioned interim reply with headings whose first line did not answer the maintainer's question (road-generator 2026-12-14); root cause: the reply shape rule reaches the session only after the reply is sent, as a Stop block, so a long status reply is written first and judged second; prevention: put the shape (answer first, no headings, 8 lines) in the prompt-time context

kit-bug-shape: cap:bug:process-failure-coordinator-sent-a-sectioned-int:2aa22d10
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Built as a rider on the prompt carrier every open session runs: hooks/reply-shape-notice.mjs puts one line in context on every main-thread prompt, task notifications included: first line answers the last question, no headings, about the project line ceiling (8 by default) as a soft one, commit lists to the ticket or a file. Silent for a subagent, an asked-to-expand or slash-command prompt, a closing-reply exclusion and a folder without a store. The gate is unchanged. Commit 0658489d, published. Tests: reply-shape-notice 12 (5 failed before), closing-reply-gate 47, riders 17 passed. A mid-turn interim message written long after the prompt gets the line only through that prompt.
### comment #1 [2026-12-24 06:34] @claude
Same shape again 2026-12-23, claude-kit main thread: a closing reply with bold section headings, sent without the q gates reply --draft dry run. The closing-reply Stop check refused it and it was rewritten.

## History
- [2026-12-15 03:27] (created) bug — Process failure: coordinator sent a sectioned interim reply with headings whose first line did not answer the maintainer's question…
- [2026-12-15 04:38] (landed) 0658489d reply-shape-notice: every prompt states the closing-reply shape before the reply is written (implements KIT-T1944)
- [2026-12-15 04:38] (status) todo → review
- [2026-12-24 06:34] (comment) @claude: Same shape again 2026-12-23, claude-kit main thread: a closing reply with bold section headings, sent without the q gate (full comment #1 in ## Notes)
