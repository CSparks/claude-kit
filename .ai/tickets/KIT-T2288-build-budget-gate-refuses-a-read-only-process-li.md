---
id: KIT-T2288
title: Build-budget gate refuses a read-only process listing because the command text names cargo.exe. Seen by the KIT-T2265 agent on 2026-12-24.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T18:39:59Z
updated: 2026-12-25T08:20:55Z
---

## Description
Build-budget gate refuses a read-only process listing because the command text names cargo.exe. Seen by the KIT-T2265 agent on 2026-12-24.

kit-bug-shape: cap:bug:build-budget-gate-refuses-a-read-only-process-li:b56ff1c4
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-24 18:39] (created) bug — Build-budget gate refuses a read-only process listing because the command text names cargo.exe. Seen by the KIT-T2265 agent on 2026-12-24.
- [2026-12-25 08:20] (comment) @claude: Cause: the word reader of broker-calls split joined quoted pieces (name=''cargo.exe'' inside a single-quoted bash word)  (full comment #1 in ## Notes)
### comment #1 [2026-12-25 08:20] @claude
Cause: the word reader of broker-calls split joined quoted pieces (name=''cargo.exe'' inside a single-quoted bash word) into separate words, so 'cargo.exe' was unwrapped as a command (transcript agent-a7a494575779f79e1 line 796). Fixed in the Rust port, commit 6f39edfc, with the recorded listing and controls (car''go, cargo'.exe', doubled PowerShell quotes) as tests. hooks/lib/broker-calls.mjs still has the fault and was left unchanged.
- [2026-12-25 08:20] (status) todo → review
- [2026-12-25 08:28] (comment) @claude: Note for the port: the Rust word rule now differs on purpose from hooks/lib/broker-calls.mjs (KIT-D217 list of deliberat (full comment #2 in ## Notes)
### comment #2 [2026-12-25 08:28] @claude
Note for the port: the Rust word rule now differs on purpose from hooks/lib/broker-calls.mjs (KIT-D217 list of deliberate differences): it passes the recorded listing, and is stricter on joined quotes (bash -c 'car''go build', FOO='a b' cargo build).
