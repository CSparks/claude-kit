---
id: KIT-T2514
title: A kit test that names no fixture store files into the real one: scripts/kit-bug.mjs kitStoreRoot falls back to the machine registry, so a…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T18:33:08Z
updated: 2026-12-28T18:33:08Z
---

## Description
A kit test that names no fixture store files into the real one: scripts/kit-bug.mjs kitStoreRoot falls back to the machine registry, so a test calling fileKitBug without CLAUDE_KIT_BUG_STORE writes a real ticket. Seen 2026-12-28: the first two runs of the new scripts/kit-bug-dedup.test.mjs filed KIT-T2513 (closed as superseded). Process failure of the agent that wrote the test; the test is fixed, the default is not. Wants a test run to refuse the registry store unless named.

kit-bug-shape: cap:bug:a-kit-test-that-names-no-fixture-store-files-int:b01f8fd2
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-28 18:33] (created) bug — A kit test that names no fixture store files into the real one: scripts/kit-bug.mjs kitStoreRoot falls back to the machine registry, so a…
