---
id: KIT-T2252
title: uncommitted hand-write-detect.mjs change for KIT-T2212 in the claude-kit checkout turns shell-attribution's KIT-T1010 control red (72…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T09:08:06Z
updated: 2026-12-24T10:23:23Z
---

## Description
uncommitted hand-write-detect.mjs change for KIT-T2212 in the claude-kit checkout turns shell-attribution's KIT-T1010 control red (72 passed, 1 failed; 73 passed on the committed tree): a shell rewrite is excused when the other lane's record lands after it; do not commit it as is

kit-bug-shape: cap:bug:uncommitted-hand-write-detect-mjs-change-for-kit:acc9b050
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-24 09:08] (created) bug — uncommitted hand-write-detect.mjs change for KIT-T2212 in the claude-kit checkout turns shell-attribution's KIT-T1010 control red (72…
- [2026-12-24 09:37] (comment) @claude: Cause: the recorder hashes the file as it finds it, so a shell rewrite landing before the other lane's recorder ran was  (full comment #1 in ## Notes)
### comment #1 [2026-12-24 09:37] @claude
Cause: the recorder hashes the file as it finds it, so a shell rewrite landing before the other lane's recorder ran was recorded as that tool's content, and the new late-record wait then excused it (shell-attribution KIT-T1010 control). Fix in progress: a record that differs from its writer's own pre-write prediction vouches for nothing.
- [2026-12-24 10:23] (comment) @claude: Fixed in tool-writes.mjs and tool-write-record.mjs. Runs: shell-attribution 73/0, hand-write-other-writer 11/0, edit-seq (full comment #2 in ## Notes)
### comment #2 [2026-12-24 10:23] @claude
Fixed in tool-writes.mjs and tool-write-record.mjs. Runs: shell-attribution 73/0, hand-write-other-writer 11/0, edit-sequences 14/0 (its original late-confirmation control restored), detect 90/0, codex-writes 27/0, restore 29/0, source-shell-gate-delete 75/0. The control was also timing dependent on the older path: a record landing before judgement excused the call.
- [2026-12-24 10:23] (status) todo → review
