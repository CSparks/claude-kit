---
id: KIT-T2460
title: hooks/gate-wiring.test.mjs case 'flush blocks once, naming both gates that never loaded' fails in the claude-kit checkout, 2026-12-27;…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T20:23:42Z
updated: 2026-12-27T21:38:49Z
---

## Description
hooks/gate-wiring.test.mjs case 'flush blocks once, naming both gates that never loaded' fails in the claude-kit checkout, 2026-12-27; hooks/flush.mjs holds another writer's uncommitted UAT change (uatStop now reads uatRoot()), the likely cause, not proven

kit-bug-shape: cap:bug:hooks-gate-wiring-test-mjs-case-flush-blocks-onc:ea57e299
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Not caused by the uncommitted hooks/flush.mjs: the test failed the same way in the published export of commit 50a246a3. Cause: since KIT-T2283 (87950924) hooks.json loads a module and names no gate script, so nothing can be missing; the Rust hook says the same in hook-flush/src/wiring.rs. The last case now asserts that. A session whose module did not load is told by service-module/loaded.mjs, tested there. hooks/gate-wiring.test.mjs: 17 passed, 0 failed.

## History
- [2026-12-27 20:23] (created) bug — hooks/gate-wiring.test.mjs case 'flush blocks once, naming both gates that never loaded' fails in the claude-kit checkout, 2026-12-27;…
- [2026-12-27 21:07] (landed) aaeacc09 Two red tests follow the code again: environment names that are only set or matched, and a hooks.json that names no gate
- [2026-12-27 21:38] (status) todo → review
