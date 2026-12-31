---
id: KIT-T2680
title: commit gate: a commit whose git -C names a folder by a variable passes unjudged: R=$PWD; T=$(mktemp -d); cd $T; git -C $R commit -m x was…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T18:41:12Z
updated: 2026-12-31T18:41:12Z
---

## Description
commit gate: a commit whose git -C names a folder by a variable passes unjudged: R=$PWD; T=$(mktemp -d); cd $T; git -C $R commit -m x was let go in a test project with an uncited code change. The variable is read as a folder name that does not exist, so no repository is found and the gate passes. Older than KIT-T2679. A fix makes the check stricter.

kit-bug-shape: cap:bug:commit-gate-a-commit-whose-git-c-names-a-folder-:0e6c33b8
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-31 18:41] (created) bug — commit gate: a commit whose git -C names a folder by a variable passes unjudged: R=$PWD; T=$(mktemp -d); cd $T; git -C $R commit -m x was…
