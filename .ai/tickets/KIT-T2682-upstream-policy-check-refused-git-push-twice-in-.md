---
id: KIT-T2682
title: upstream-policy check refused git push twice in a row with 'git was too slow for the check time limit' on a loaded machine (marblequest,…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T18:51:56Z
updated: 2026-12-31T19:20:12Z
---

## Description
upstream-policy check refused git push twice in a row with 'git was too slow for the check time limit' on a loaded machine (marblequest, main); the push cannot proceed while builds run

kit-bug-shape: cap:bug:upstream-policy-check-refused-git-push-twice-in-:3b74ef56
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: 10 git starts one after the other per push with a submodule, two of them repeats; both refused pushes reached the 15 s limit after 8. Now 8 questions, asked side by side, and one config call for a bare push. Git still gives every answer. Tests: slow_git (22.9 s before, 8.7 s now, with 2 s per git), guards 7, cost 2, parity 4 passed. Live effect not measured: it needs a publish.

## History
- [2026-12-31 18:51] (created) bug — upstream-policy check refused git push twice in a row with 'git was too slow for the check time limit' on a loaded machine (marblequest,…
- [2026-12-31 19:20] (landed) c2265620 The push check asks git each question once and side by side (implements KIT-T2682)
- [2026-12-31 19:20] (status) todo → review
