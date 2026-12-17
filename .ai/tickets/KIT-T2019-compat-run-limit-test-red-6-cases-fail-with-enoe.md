---
id: KIT-T2019
title: compat-run-limit.test red: 6 cases fail with ENOENT on the hang hook's pid file (hooks/hang.pid in the copied launcher dir), so the hang…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T17:56:30Z
updated: 2026-12-17T18:34:09Z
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

## Notes
Cause: the test copies the launcher into a temp folder by following its relative imports, and its follower read only import lines, never re-exports. Since blocks-hit imports the orphan-shell check (39887a7b, KIT-T2014), the launcher reaches lib.mjs, which re-exports readStdin from lib/stdin.mjs; that file was never copied, so every launch in the temp folder died on a missing module, the hang hook never started and hang.pid was never written. Fix: the follower also follows export-from lines. The launcher itself was never broken: the real hooks folder has every file. compat-run-limit 16/0 after, 7 failures and a crash before.

## History
- [2026-12-17 17:56] (created) bug — compat-run-limit.test red: 6 cases fail with ENOENT on the hang hook's pid file (hooks/hang.pid in the copied launcher dir), so the hang…
- [2026-12-17 18:30] (status) todo → doing
- [2026-12-17 18:34] (status) doing → review
