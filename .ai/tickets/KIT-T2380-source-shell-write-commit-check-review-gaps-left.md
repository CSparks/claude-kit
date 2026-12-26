---
id: KIT-T2380
title: source-shell-write commit check: review gaps left by KIT-T2366, no code until the maintainer signs (automated review findings wait for…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T03:53:36Z
updated: 2026-12-26T03:53:36Z
---

## Description
source-shell-write commit check: review gaps left by KIT-T2366, no code until the maintainer signs (automated review findings wait for him): an Edit after shell bytes were staged clears the mark; 'cd x && git commit' and 'git -C' never get the plain-commit exception; marks are per session, so one agent's unreleasable mark holds every other agent's non-plain commit

kit-bug-shape: cap:bug:source-shell-write-commit-check-review-gaps-left:ef5821d7
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-26 03:53] (created) bug — source-shell-write commit check: review gaps left by KIT-T2366, no code until the maintainer signs (automated review findings wait for…
