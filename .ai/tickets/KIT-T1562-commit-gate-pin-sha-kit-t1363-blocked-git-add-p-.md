---
id: KIT-T1562
title: commit-gate pin-sha (KIT-T1363) blocked 'git add -- $P/a.rs ... && git commit' in road-generator claiming the commit moves the rapid-game gi
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-11-25T19:41:42Z
updated: 2026-12-10T02:47:53Z
---

## Description
commit-gate pin-sha (KIT-T1363) blocked 'git add -- $P/a.rs ... && git commit' in road-generator claiming the commit moves the rapid-game gitlink (015bed0a vs 6afacb5f) although the gitlink was only modified in the worktree and never staged; the same add+commit chain with literal paths passed twice minutes earlier, so the gate likely treats unexpanded shell variables in the git add paths as staging every modified path including the submodule

kit-bug-shape: cap:bug:commit-gate-pin-sha-kit-t1363-blocked-git-add-p-:cd943989
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Reverted per RDG-D191 (9d8976fb); the proper fix is KIT-T1585, one lexer for every gate, landed whole.
Recurred 2026-12-09 in road-generator: P=crates/rdg-editor/src/props && git add -- $P/... && git commit was refused (rapid-game unstaged). Fixed in 47cd6189: sameCommandAdds expands only variables shell-variables.mjs assignedValues proves; hooks/pin-sha-variable-add.test.mjs 7 passed (2 failed before the fix); pin-sha-push, commit-gate, commit-gate-git-call, commit-gate-message-file, commit-foreign-newdir, commit-submodule-pin pass.
Security review fix in 6f1fc42d: a PowerShell variable followed by a character that continues an expression stays unresolved (whole-tree add); hooks/pin-sha-variable-add.test.mjs 15 passed.
### comment #1 [2026-12-23 22:59] @claude
Regressed 2026-12-23 in D:/dev/road-generator: git add of 14 explicit paths then git commit -F in ONE call was refused as moving the rapid-game pointer though rapid-game was not among the added paths and index and HEAD both held 3c5cbe01. The gate runs before the add and seems to judge the working tree. To fix: judge the paths the call's own git add names, or say staging and committing need separate calls.
### comment #2 [2026-12-24 04:35] @claude
Regression fixed: the refused call was F=dir; [ ! -s .git/index.lock ] && rm -f ...; git add $F/a ...; git commit. The test command left F unprovable, so the add was read as the whole tree. [ and test now leave variables alone, and the pin refusal says when an add was read as the whole tree and to use literal paths or separate calls. Test: hooks/pin-sha-variable-add.test.mjs.

## History
- [2026-11-25 19:41] (created) bug — commit-gate pin-sha (KIT-T1363) blocked 'git add -- $P/a.rs ... && git commit' in road-generator claiming the commit moves the rapid-game gi
- [2026-11-25 19:49] (landed) 906c4d34 commit-gate pin-sha: a git add whose pathspec holds a variable reaches a submodule only through its literal tail (implem
- [2026-11-25 19:56] (landed) b886b880 commit-gate pin-sha: narrow an add by its literal tail only for double-quoted expansions; fail closed on .. , magic, glo
- [2026-11-25 20:07] (landed) 6f34f89d commit-gate pin-sha: judge a staged-mode pointer from the index plus the adds that certainly stage it; drop the literal-
- [2026-11-25 20:12] (landed) 1696f2fc commit-gate pin-sha: a bare commit records the index; only an add git matches to the pointer reads the work tree (implem
- [2026-11-25 20:22] (landed) 77f2a171 commit-gate pin-sha: one fail-closed rule for where a pointer is read, replacing the narrowing (implements KIT-T1562, se
- [2026-11-25 22:22] (landed) 9d8976fb commit-gate pin-sha: revert the pointer-read narrowing and its reach rule to the fail-closed read (implements KIT-T1562,
- [2026-12-10 02:47] (landed) 47cd6189 commit gate: a same-command git add reads a variable the command provably assigns, so named files no longer count as sta
- [2026-12-10 02:47] (status) todo → review
- [2026-12-10 03:21] (landed) 6f1fc42d shell variables: a PowerShell variable that continues an expression stays unresolved (implements KIT-T1562)
- [2026-12-23 22:59] (comment) @claude: Regressed 2026-12-23 in D:/dev/road-generator: git add of 14 explicit paths then git commit -F in ONE call was refused a (full comment #1 in ## Notes)
- [2026-12-24 04:35] (comment) @claude: Regression fixed: the refused call was F=dir; [ ! -s .git/index.lock ] && rm -f ...; git add $F/a ...; git commit. The t (full comment #2 in ## Notes)
