---
id: KIT-T2232
title: road-generator .git/index.lock left behind twice on 2026-12-23 (18:12 and 22:11), zero bytes, no git process of that age alive; every…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T04:59:47Z
updated: 2026-12-24T10:26:37Z
---

## Description
road-generator .git/index.lock left behind twice on 2026-12-23 (18:12 and 22:11), zero bytes, no git process of that age alive; every commit in the checkout then fails until someone moves it. Suspected cause, not proven: a hook runs git status (which takes the index lock to refresh it) and is killed on its timeout. Fix: every read-only git call in hooks and scripts runs with GIT_OPTIONAL_LOCKS=0 or git --no-optional-locks; orient names a lock older than 10 minutes with no owner.

kit-bug-shape: cap:bug:road-generator-git-index-lock-left-behind-twice-:bc54a189
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-24 04:59] (created) bug — road-generator .git/index.lock left behind twice on 2026-12-23 (18:12 and 22:11), zero bytes, no git process of that age alive; every…
- [2026-12-24 10:26] (comment) @claude: Fixed: compat-core sets GIT_OPTIONAL_LOCKS=0 for every hook and its git, and lib/exec.mjs git/gitTry set it for kit scri (full comment #1 in ## Notes)
### comment #1 [2026-12-24 10:26] @claude
Fixed: compat-core sets GIT_OPTIONAL_LOCKS=0 for every hook and its git, and lib/exec.mjs git/gitTry set it for kit scripts. git-optional-locks.test.mjs 4/0 (red 3 of 4 before). A killed hook holding the lock is still the suspected cause, not proven: a lock left by a harness-killed git add or commit would not be covered. Orientation already names a stale lock. The five .rhai false blames reported with it are the KIT-T2212 shape, fixed in 515cc17b.
- [2026-12-24 10:26] (status) todo → review
