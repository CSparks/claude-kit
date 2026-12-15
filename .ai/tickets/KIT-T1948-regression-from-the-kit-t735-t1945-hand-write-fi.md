---
id: KIT-T1948
title: Regression from the KIT-T735/T1945 hand-write fix: under build load the pre-call tree snapshot passes its time limit and the hook now…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-15T06:40:05Z
updated: 2026-12-15T06:40:05Z
---

## Description
Regression from the KIT-T735/T1945 hand-write fix: under build load the pre-call tree snapshot passes its time limit and the hook now refuses every non-inert shell call ('could not be checked ... did not run'), so a session cannot run even gate-strictness mark or cap while a rustc build runs; the claude-kit checkout also sits at the 5000-entry snapshot cap. Needs a snapshot that scales (git status based, or scoped to the call) and a fail-closed path that does not block calls that cannot write

kit-bug-shape: cap:bug:regression-from-the-kit-t735-t1945-hand-write-fi:306bdd6f
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Regression and third security review, fixed. Cause of the regression: every call took the tree snapshot, and a stalled scan (one measured 36 s on road-generator right after a test run; at rest 1.3 s: status 0.2 s, ignore scan 1.0 s) passed the 15 s limit, so the new fail-closed path refused readers too. Fix: (a) Pre takes no snapshot of a call that cannot write (readers, kit verbs including gate-strictness now, builds): Pre of gate-strictness and cap measured 150 to 460 ms; (b) the check has the long hook limit, so one stalled scan is no refusal; a call that can write is still refused if it ends at the limit. Review findings: (1) the launcher now finds the repo as the hook does (the command own directory), test with a cd into another repo; (2) a snapshot left with no Post, older than 11 minutes (no call can still be running), counts as an unjudged call, so the commit gate learns of calls the launcher could not name, and a failed call is covered too; the no-payload message no longer advises a rerun; (3) the ledger entry stores the verdict only, never the command, and turn state dirs are created 0700 and files 0600 (not checked on Windows). Not done: the snapshot of a call that can write still walks the whole tree (about 1.3 s at rest); the 5000 entry cap is unchanged.

## History
- [2026-12-15 06:40] (created) bug — Regression from the KIT-T735/T1945 hand-write fix: under build load the pre-call tree snapshot passes its time limit and the hook now…
