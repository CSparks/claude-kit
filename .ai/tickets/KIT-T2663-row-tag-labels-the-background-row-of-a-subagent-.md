---
id: KIT-T2663
title: row-tag labels the background row of a subagent with the model of the main thread: it reads payload transcript_path, which is the main…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T15:26:08Z
updated: 2026-12-31T17:54:03Z
---

## Description
row-tag labels the background row of a subagent with the model of the main thread: it reads payload transcript_path, which is the main transcript, and not call.transcript(), the agent's own (read in the code while fixing KIT-T2662, not seen live)

kit-bug-shape: cap:bug:row-tag-labels-the-background-row-of-a-subagent-:832ce618
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed 2026-12-31: row-tag reads the own transcript of the agent, or its meta file while it has said nothing. Test: hook-row-tag/tests/labels.rs the_row_of_a_subagent_carries_its_own_model.

## History
- [2026-12-31 15:26] (created) bug — row-tag labels the background row of a subagent with the model of the main thread: it reads payload transcript_path, which is the main…
- [2026-12-31 17:54] (status) todo → review
- [2026-12-31 17:56] (landed) 5fde7ff0 A subagent's background row carries the subagent's own model (implements KIT-T2663)
