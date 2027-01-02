---
id: KIT-T2752
title: kit-build hashes every untracked file of the build's tree before starting cargo (crates/kit-build/src/align.rs overlay_of: git status…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2027-01-02T06:51:25Z
updated: 2027-01-02T06:51:25Z
---

## Description
kit-build hashes every untracked file of the build's tree before starting cargo (crates/kit-build/src/align.rs overlay_of: git status --untracked-files=all then hash-object --stdin-paths), silently and with no time bound: GrooveGrid's unignored root target/ (50,006 files) stalled three cargo runs, two to their 1200 s limit, output showing only the core-budget line. Fix: skip build output dirs, bound or warn with the file count, print that it is hashing; a run stopped at its limit before cargo started should say so.

kit-bug-shape: cap:bug:kit-build-hashes-every-untracked-file-of-the-bui:bbc5bfe0
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in 8ac5810b, published. Marble Quest measured 2027-01-02: 213 untracked files, about 2.5 s per build (status 0.1 s, hashing 2.2 s), not a delay to act on.

## History
- [2027-01-02 06:51] (created) bug — kit-build hashes every untracked file of the build's tree before starting cargo (crates/kit-build/src/align.rs overlay_of: git status…
