---
id: KIT-T2679
title: commit-foreign judges a git commit in a scratch repository (outside every registered project) as a commit in marblequest.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T18:17:24Z
updated: 2026-12-31T18:41:10Z
---

## Description
commit-foreign judges a git commit in a scratch repository (outside every registered project) as a commit in marblequest. Seen 2026-12-31 by the reviewer agent a148e4d823b100c42 while it tried a git case in a temp folder. Wanted: the repository the commit runs in decides, by its own root.

kit-bug-shape: cap:bug:commit-foreign-judges-a-git-commit-in-a-scratch-:b80f2b6e
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: the refused line was T=$(mktemp -d); cd $T; git init -q r; cd r; ... git commit. The gate cannot name the folder $T, so it judged the commit in the folder the line left, marblequest. Fixed in b68b1528: hook-commit-gate/src/scratch.rs passes a line only when it proves that every commit runs in a folder the line itself made with mktemp -d (plain chain, one mktemp, entered by cd, no way back, no -C, no git variables, temp folder outside every repository). Any other line is judged as before. Still judged as the project: a scratch folder made by mkdir in the same line, a function or group round the commit. Tests: hook-commit-gate scratch 2 passed, scratch unit tests 3 passed, folders 9, chain 5, kit-shell folder_moves 3. Not published.

## History
- [2026-12-31 18:17] (created) bug — commit-foreign judges a git commit in a scratch repository (outside every registered project) as a commit in marblequest.
- [2026-12-31 18:40] (landed) b68b1528 A commit in a repository the command makes in a new temp folder is not judged as the project's (implements KIT-T2679)
- [2026-12-31 18:41] (status) todo → review
