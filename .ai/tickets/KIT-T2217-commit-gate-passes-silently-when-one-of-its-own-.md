---
id: KIT-T2217
title: commit gate passes silently when one of its own checks throws: a missing import made three other-writer checks accept every commit with no…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-23T21:53:02Z
updated: 2026-12-23T22:23:55Z
---

## Description
commit gate passes silently when one of its own checks throws: a missing import made three other-writer checks accept every commit with no message. Root cause: the check runner catches the error and treats it as a pass without reporting it.

kit-bug-shape: cap:bug:commit-gate-passes-silently-when-one-of-its-own-:49fdb590
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-23 21:53] (created) bug — commit gate passes silently when one of its own checks throws: a missing import made three other-writer checks accept every commit with no…
- [2026-12-23 22:23] (comment) @claude: Fix: every check in commit-gate reports a throw through hooks/lib/check-fault.mjs: named with the error to the agent (ad (full comment #1 in ## Notes)
### comment #1 [2026-12-23 22:23] @claude
Fix: every check in commit-gate reports a throw through hooks/lib/check-fault.mjs: named with the error to the agent (additionalContext when allowed, stderr on a refusal), one kit ticket per gate and check. Warn, not refuse: a refusal would stop every commit on the machine, the repair commit included, and publish needs a commit. No gate's blocking changed. commit-gate-fault.test 6 passed, commit-gate.test 42, staged-patch 7, staged-unclaimed 13.
- [2026-12-23 22:23] (status) todo → review
