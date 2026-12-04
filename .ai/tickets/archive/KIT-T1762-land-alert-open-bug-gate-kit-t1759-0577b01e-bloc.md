---
id: KIT-T1762
title: land-alert open-bug gate (KIT-T1759, 0577b01e) blocks a landing whose commits implement the open bug's own ticket: GrooveGrid 87686887 and 8
type: bug
status: done
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-04T23:39:57Z
updated: 2026-12-04T23:41:36Z
fixed_commit: 6c3f5418
---

## Description
land-alert open-bug gate (KIT-T1759, 0577b01e) blocks a landing whose commits implement the open bug's own ticket: GrooveGrid 87686887 and 80b3e137 are GG-T277 commits (crash-handler fix and drop test) and the gate names GG-T277 as an open bug reached by them, demanding a maintainer waiver. Root cause: the match ignores which ticket the landed commits cite; commits citing the bug's own id are work on it, not a feature hand-off past it.

kit-bug-shape: cap:bug:land-alert-open-bug-gate-kit-t1759-0577b01e-bloc:d82b8e46
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in 6c3f5418: openBugsReaching skips a bug whose id a landed commit message cites (implements X, X: prefix, bare cite); other tickets still block. Tested in hooks/land-alert-open-bugs.test.mjs (15 passed).

## History
- [2026-12-04 23:39] (created) bug — land-alert open-bug gate (KIT-T1759, 0577b01e) blocks a landing whose commits implement the open bug's own ticket: GrooveGrid 87686887 and 8
- [2026-12-04 23:41] (status) todo → done
