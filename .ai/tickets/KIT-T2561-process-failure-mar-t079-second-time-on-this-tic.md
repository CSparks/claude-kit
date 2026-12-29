---
id: KIT-T2561
title: Process failure (MAR-T079, second time on this ticket): a writer agent handed back with its last edit covered only by another agent's…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T10:57:54Z
updated: 2026-12-29T10:57:54Z
---

## Description
Process failure (MAR-T079, second time on this ticket): a writer agent handed back with its last edit covered only by another agent's build. Root cause: the last edit was refused by checkout-holder after its 239 s wait, the agent's own cargo check was sent in the same batch and so ran before the resent edit landed, and nothing said the check was stale until the hand-back gate crate-check. Prevention wanted: when an edit lands in a crate after that agent's last check of it, the edit's receipt says so (check now stale, run cargo check -p <crate>).

kit-bug-shape: cap:bug:process-failure-mar-t079-second-time-on-this-tic:0222e540
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
The KIT-T2557 note as first committed did NOT cover this: a4db8605's check went out as builds --run at 10:39, was still running when the call returned at 10:50:20 (run started 10:47:34) and so was never in the check record; the resent edit of plugin.rs landed 10:51:29 and, keyed on the newest passing check, the note stayed silent. Extended the same note: it now re-arms on the writer's newest passing check OR newest sent compile (crate-check keeps the time it saw one, builds --run included), so that edit is answered with cargo check. Not covered: an edit under tests/ or examples/, which the hand-back hold counts and this note does not (those are not in other writers' library build). Unpublished.

## History
- [2026-12-29 10:57] (created) bug — Process failure (MAR-T079, second time on this ticket): a writer agent handed back with its last edit covered only by another agent's…
