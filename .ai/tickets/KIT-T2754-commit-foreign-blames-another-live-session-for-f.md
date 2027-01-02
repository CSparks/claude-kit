---
id: KIT-T2754
title: commit-foreign blames another live session for files that session committed earlier and holds no change in: 2027-01-02 the 20 agents/*.md,…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2027-01-02T07:05:37Z
updated: 2027-01-02T07:05:37Z
---

## Description
commit-foreign blames another live session for files that session committed earlier and holds no change in: 2027-01-02 the 20 agents/*.md, clean before scripts/sync-rule-block-agents.mjs rewrote them for this writer (git diff: one rule line each, all its own), were refused as session d8e82047's uncommitted work. Its old claim outlives its commit, and a generator's writes are credited to no writer.

kit-bug-shape: cap:bug:commit-foreign-blames-another-live-session-for-f:e2bb751e
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: the refused commit named the folder agents, and a folder does not settle which of two doubted sessions wrote a file (KIT-T2461, deliberate). Both sessions held only doubted credit, from calls that ran together. 0d4e6bd3 keeps the rule and makes the refusal list the files that pass by name. Open: a command's writes are still credited to every session whose call ran beside it.

## History
- [2027-01-02 07:05] (created) bug — commit-foreign blames another live session for files that session committed earlier and holds no change in: 2027-01-02 the 20 agents/*.md,…
- [2027-01-02 07:25] (landed) 0d4e6bd3 A refused folder commit says which files are this session's too and pass by name (implements KIT-T2754)
