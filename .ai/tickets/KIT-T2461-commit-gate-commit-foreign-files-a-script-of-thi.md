---
id: KIT-T2461
title: commit-gate (commit-foreign): files a script of this writer wrote are credited to another live session whose shell call overlapped it, so…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T20:39:25Z
updated: 2026-12-28T00:31:47Z
---

## Description
commit-gate (commit-foreign): files a script of this writer wrote are credited to another live session whose shell call overlapped it, so the writer's own commit is refused. Case: node scripts/sync-rule-block-agents.mjs rewrote 20 clean agents/*.md; the commit by explicit path was refused as session d1cc84dd's work (road-generator/rapid-game), though the writer holds the credit too and the two sessions' calls only overlapped in time. Root cause: hook-shell-writes credits a file two calls may have changed to both, and overlapping_holders refuses on the other's credit even when the committing writer is credited and the other session never named the path.

kit-bug-shape: cap:bug:commit-gate-commit-foreign-files-a-script-of-thi:f3eabe2e
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
For Chris to know, since it widens who may commit: before, neither session could commit a file changed while shell calls of both ran together. Now either can, by naming the file, also the one whose call only ran beside the change. Undo: revert b016df74.

## Cause and fix: a change made while shell calls of two sessions ran together was held against the writer who made it

When a file changes while shell calls of two sessions run at the same time, the kit cannot tell which call changed it and credits both on purpose. The credit did not say it was in doubt, so the commit check read the other session's credit as a sure write and refused the commit. That is how 20 agent definition files, rewritten by one script, became "another writer's".

**Fix.** The credit now says when it is in doubt (field `d` in the write ledger). The commit check drops another session's claim on a file only when all of these hold: the commit names the file itself, the committing session is credited with it too, and the other session has no sure write of it that is still uncommitted.

**Still refused, each with a test:** a commit by folder (`-- agents`, `-- .`) or `-am`; a file the other session surely wrote; a file the committing session has no credit for. Credits written before the new runtime carry no doubt mark and are judged as before.

Test: hook-commit-gate --test doubted, 5 passed.

## History
- [2026-12-27 20:39] (created) bug — commit-gate (commit-foreign): files a script of this writer wrote are credited to another live session whose shell call overlapped it, so…
- [2026-12-28 00:31] (status) todo → review
- [2026-12-28 00:31] (landed) b016df74 A change made while two sessions' calls ran together no longer blocks its writer's commit (implements KIT-T2461)
