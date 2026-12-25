---
id: KIT-T2287
title: Source-write gate refuses a test run wrapped in time ( ... ): the group is judged as a write.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T18:39:56Z
updated: 2026-12-25T08:20:52Z
---

## Description
Source-write gate refuses a test run wrapped in time ( ... ): the group is judged as a write. Seen three times by the KIT-T2265 agent on 2026-12-24.

kit-bug-shape: cap:bug:source-write-gate-refuses-a-test-run-wrapped-in-:be4ff913
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-24 18:39] (created) bug — Source-write gate refuses a test run wrapped in time ( ... ): the group is judged as a write.
- [2026-12-25 08:20] (comment) @claude: Cause: the JavaScript source-shell reader could not pair the text after 'time (' and refused it as ambiguous (three reco (full comment #1 in ## Notes)
### comment #1 [2026-12-25 08:20] @claude
Cause: the JavaScript source-shell reader could not pair the text after 'time (' and refused it as ambiguous (three recorded commands: GrooveGrid transcript agent-a7a494575779f79e1 lines 418-420, shape: time (timeout 160 node <test> > target/x.txt 2>&1); echo; q code ... | head). Outcome: handed to the port. KIT-D219 replaces that reader in the Rust hooks; commit 10605822 adds a destructive-gate test that the recorded shape passes and that a reset, checkout or rm inside time ( ) is refused. The JavaScript was not changed: it goes away at go-live and keeps the false refusal until then.
- [2026-12-25 08:20] (status) todo → review
- [2026-12-25 08:28] (comment) @claude: Correction to comment 1: the exact trigger was NOT located. The refusal text is emitted by hooks/lib/code-fed-hits.mjs:6 (full comment #2 in ## Notes)
### comment #2 [2026-12-25 08:28] @claude
Correction to comment 1: the exact trigger was NOT located. The refusal text is emitted by hooks/lib/code-fed-hits.mjs:64 (code piped into an interpreter that may reach a shell); the write words reported were '>' and 'copy' (the latter from a file name). Whether 'time (' itself or another part of the recorded line sets it off was not isolated.
