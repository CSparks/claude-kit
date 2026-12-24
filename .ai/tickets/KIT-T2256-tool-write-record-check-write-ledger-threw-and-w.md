---
id: KIT-T2256
title: tool-write-record check write-ledger threw and was skipped: holdsInput is not defined
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T09:53:37Z
updated: 2026-12-24T10:23:17Z
---

## Description
ReferenceError: holdsInput is not defined
    at file:///D:/dev/claude-kit/hooks/tool-write-record.mjs:33:98
    at process.processTicksAndRejections (node:internal/process/task_queues:103:5)

kit-bug-shape: gate-check-error:tool-write-record:write-ledger
first seen in dg-R6DmhH. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-24 09:53] (created) bug — tool-write-record check write-ledger threw and was skipped: holdsInput is not defined
- [2026-12-24 10:23] (comment) @claude: Not a committed fault: the writer of KIT-T2252 added the call to holdsInput in the live hook one edit before its import, (full comment #1 in ## Notes)
### comment #1 [2026-12-24 10:23] @claude
Not a committed fault: the writer of KIT-T2252 added the call to holdsInput in the live hook one edit before its import, and the recorder ran from the work tree between the two. Fixed by the next edit (import present; recorder tests pass). Prevention: in a live hook, edit the import before the line that uses it.
- [2026-12-24 10:23] (status) todo → review
