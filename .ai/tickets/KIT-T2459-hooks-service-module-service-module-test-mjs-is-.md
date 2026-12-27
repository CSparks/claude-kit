---
id: KIT-T2459
title: hooks/service-module/service-module.test.mjs is red on main: the module does not send GIT_CONFIG_COUNT, NODE_PATH and CLAUDE_KIT_INDEXER,…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T20:23:33Z
updated: 2026-12-27T21:38:40Z
---

## Description
hooks/service-module/service-module.test.mjs is red on main: the module does not send GIT_CONFIG_COUNT, NODE_PATH and CLAUDE_KIT_INDEXER, names the Rust crates tree-changes (src/leads.rs) and kit-base (src/quiet_work.rs) mention; found 2026-12-27 while testing KIT-T2457, which touched neither. Probable root cause: the test counts names Rust only lists or sets, as 1a8ae486 fixed for others

kit-bug-shape: cap:bug:hooks-service-module-service-module-test-mjs-is-:372e9f3a
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in the test's exempt list: GIT_CONFIG_COUNT is a name the Rust code sets, counting on from its own environment (sending it without its numbered keys would break git); NODE_PATH and CLAUDE_KIT_INDEXER are only looked for in a command's text. hooks/service-module/service-module.test.mjs: 42 passed, 0 failed.

## History
- [2026-12-27 20:23] (created) bug — hooks/service-module/service-module.test.mjs is red on main: the module does not send GIT_CONFIG_COUNT, NODE_PATH and CLAUDE_KIT_INDEXER,…
- [2026-12-27 21:07] (landed) aaeacc09 Two red tests follow the code again: environment names that are only set or matched, and a hooks.json that names no gate
- [2026-12-27 21:38] (status) todo → review
