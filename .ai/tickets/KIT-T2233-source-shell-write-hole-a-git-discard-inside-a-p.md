---
id: KIT-T2233
title: source-shell-write hole: a git discard inside a parenthesised group passes in both shells, because the closing parenthesis stays stuck to…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T05:11:08Z
updated: 2026-12-24T06:35:46Z
---

## Description
source-shell-write hole: a git discard inside a parenthesised group passes in both shells, because the closing parenthesis stays stuck to the last word. Shapes seen to pass on 2026-12-23: (git checkout -- src/a.rs).Count, (git restore src/a.rs).Count and (git reset --hard).Count. Reported by the agent on KIT-T2221, unchanged by that fix. Expected: refused exactly as the same call without the group

kit-bug-shape: cap:bug:source-shell-write-hole-a-git-discard-inside-a-p:0f5784b3
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A git discard in a group, nested group or subexpression is refused in both shells as the bare call is, and a grouped git status passes (source-shell-gate-grouped-discard 133 passed; discard, patch and wrapped tests passed)

## Plan
1.

## Notes
Cause: the word walker (hooks/lib/lead-command-walk.mjs) trims a ) only at the very end of a word, so in (git reset --hard).Count the flag read as hard).Count and the path as src/a.rs).Count.

Change: the walker also judges the text inside every unquoted parenthesis pair, at any depth, and adds its hits to those of the whole segment (a group only adds a judgement). The quote-blind search also cuts at every ). A status) word is read as status, so (git status).Count passes.

Not judged today, left for the maintainer: git stash pop, apply, drop and clear. In a ( ) group they are refused (the stuck parenthesis makes the action unknown), counted through a pipe they pass. Unchanged by this fix. Other reads with a stuck parenthesis, such as (git log).Count, stay refused. Script blocks such as {git restore a}.Invoke() were not looked at.

Tests: source-shell-gate-grouped-discard 133 passed; on the old code 76 of its 133 checks fail.

Handoff (KIT-T2233 and KIT-T2234 are not committed, pushed or published).

Uncommitted, this writer's:
- KIT-T2233: hooks/lib/lead-command-walk.mjs, hooks/lib/git-discards.mjs, hooks/source-shell-gate-grouped-discard.test.mjs, its ticket file.
- KIT-T2234: hooks/lib/test-pattern-mask.mjs, hooks/lib/shell-write-scan.mjs, hooks/source-shell-gate-test-pattern.test.mjs, its ticket file.
Both fixes must be published together or each from its own commit; their source files do not overlap.

Running when the writer ended: run-20261224055349-zz33, node target/t2233-slow.mjs, output target/t2233-slow.txt (discard, discard-live, discard-sweeps, discard-sweeps-live, stash-remedy, git-gaps, patch-apply, git-call-environment, wrapped, wrapped-copies, wrapped-runners).

Next, when it ends with exit 0: commit the KIT-T2233 paths citing KIT-T2233 (git commit -F, explicit paths after --), then the KIT-T2234 paths citing KIT-T2234, push, npm run publish:runtime, t criterion and t tick on each, t status review.

## History
- [2026-12-24 05:11] (created) bug — source-shell-write hole: a git discard inside a parenthesised group passes in both shells, because the closing parenthesis stays stuck to…
- [2026-12-24 06:35] (comment) criterion added: A git discard in a group, nested group or subexpression is refused in both shells as the bare call is, and a grouped git status passes (source-shell-gate-grouped-discard 133 passed; discard, patch and wrapped tests passed)
- [2026-12-24 06:35] (comment) ticked: A git discard in a group, nested group or subexpression is refused in both shells as the bare call is, and a grouped git status passes (source-shell-gate-grouped-discard 133 passed; discard, patch and wrapped tests passed)
- [2026-12-24 06:35] (status) todo → review
- [2026-12-24 06:37] (landed) 8025e2d9 A git discard inside parentheses is judged as the same call without them (implements KIT-T2233)
