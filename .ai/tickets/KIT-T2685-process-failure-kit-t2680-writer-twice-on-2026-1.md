---
id: KIT-T2685
title: Process failure (KIT-T2680 writer, twice on 2026-12-31): hook-commit-gate did not compile for some minutes because one batch held a Write…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T19:20:13Z
updated: 2026-12-31T19:20:13Z
---

## Description
Process failure (KIT-T2680 writer, twice on 2026-12-31): hook-commit-gate did not compile for some minutes because one batch held a Write of a file that others depend on together with the edits of those others. The Write was turned down (File has not been read yet: the file was committed or read only through q lines since), the dependent edits landed. Root cause: q lines does not count as a Read for the harness, and nothing links the calls of a batch. Prevention wanted: the edit hook, on an edit that names a module or item the crate lacks on disk, says so before it lands; until then a Write over an existing file goes alone after a fresh Read, dependent edits after it.

kit-bug-shape: cap:bug:process-failure-kit-t2680-writer-twice-on-2026-1:b4700410
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-31 19:20] (created) bug — Process failure (KIT-T2680 writer, twice on 2026-12-31): hook-commit-gate did not compile for some minutes because one batch held a Write…
