---
id: KIT-T2680
title: commit gate: a commit whose git -C names a folder by a variable passes unjudged: R=$PWD; T=$(mktemp -d); cd $T; git -C $R commit -m x was…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T18:41:12Z
updated: 2026-12-31T19:20:11Z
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

## Notes
Fifth automated security review (2026-12-31 13:17), acknowledged and not patched here by the coordinator's decision: GIT_DIR assignment glued to other text (true;GIT_DIR=, quoted env, ${env:GIT_DIR}), GIT_COMMON_DIR / GIT_INDEX_FILE / GIT_OBJECT_DIRECTORY not listed, backslash inside an option word (--git\-dir, -\C). All need a deliberately odd command; the text gate guards against honest mistakes by agents. The lasting answer is the check in git's own pre-commit hook (feature ticket filed by the kit agent today); these cases belong in its test list.

Done in 422e4a06 and 090d1587, which replace cbb85234. A git add, stage or commit names its folder by -C and a literal path or is refused, also past the time limit; --git-dir, --work-tree, GIT_DIR and GIT_WORK_TREE are refused with any value. Tests: unnamed_folder 2, folders 8, forms 3, chain 4, unit tests 14 passed. Known costs: a message on the command line that quotes such a call is refused (use -F with a file), and so is a line with another git call whose -C is a variable. Not covered: cd to a variable folder before a plain git commit. Nothing more is patched in this file; the lasting answer is KIT-T2684.

## History
- [2026-12-31 18:41] (created) bug — commit gate: a commit whose git -C names a folder by a variable passes unjudged: R=$PWD; T=$(mktemp -d); cd $T; git -C $R commit -m x was…
- [2026-12-31 18:56] (landed) cbb85234 A commit whose git -C is not written out is judged where the line stands (implements KIT-T2680)
- [2026-12-31 19:08] (landed) 422e4a06 A git add or commit names its folder by a literal path or is refused (implements KIT-T2680)
- [2026-12-31 19:20] (status) todo → review
