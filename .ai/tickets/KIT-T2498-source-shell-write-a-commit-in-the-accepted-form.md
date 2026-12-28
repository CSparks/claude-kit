---
id: KIT-T2498
title: source-shell-write: a commit in the accepted form, git commit -q -F <file> -- <one deleted, git rm'd path>, is refused for 12 marked files…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T01:57:30Z
updated: 2026-12-28T02:28:56Z
---

## Description
source-shell-write: a commit in the accepted form, git commit -q -F <file> -- <one deleted, git rm'd path>, is refused for 12 marked files it does not name; the same form passes when every named path exists on disk. rapid-game rust/audio/rg-music/examples/acid_clips.rs, 27 December, related to KIT-T2494

kit-bug-shape: cap:bug:source-shell-write-a-commit-in-the-accepted-form:55368fa9
first seen in groundswell. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: the commit gate counted a named path only when it was a file on disk, so one git rm'd path made it hold every marked file. Now a named path with nothing on disk counts when HEAD holds it as a file. Test: hook-commit-gate held_index (16 passed).

## History
- [2026-12-28 01:57] (created) bug — source-shell-write: a commit in the accepted form, git commit -q -F <file> -- <one deleted, git rm'd path>, is refused for 12 marked files…
- [2026-12-28 02:28] (status) todo → review
