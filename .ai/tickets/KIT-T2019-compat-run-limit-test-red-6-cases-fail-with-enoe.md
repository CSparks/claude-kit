---
id: KIT-T2019
title: compat-run-limit.test red: 6 cases fail with ENOENT on the hang hook's pid file (hooks/hang.pid in the copied launcher dir), so the hang…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T17:56:30Z
updated: 2026-12-17T17:56:30Z
---

## Description
compat-run-limit.test red: 6 cases fail with ENOENT on the hang hook's pid file (hooks/hang.pid in the copied launcher dir), so the hang hook never starts; reproduced with the launcher at HEAD 903ffbd9 and the working tree holding another writer's uncommitted copy-landing and inert-command edits, so it predates KIT-T2016's launcher change

kit-bug-shape: cap:bug:compat-run-limit-test-red-6-cases-fail-with-enoe:c74a0bc6
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-17 17:56] (created) bug — compat-run-limit.test red: 6 cases fail with ENOENT on the hang hook's pid file (hooks/hang.pid in the copied launcher dir), so the hang…
