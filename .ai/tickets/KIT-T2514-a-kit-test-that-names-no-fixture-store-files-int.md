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

## Notes
Fixed. The default is chosen in kitStoreRoot (scripts/kit-bug.mjs); writers now go through filingStoreRoot, which refuses a test run that sets neither CLAUDE_KIT_BUG_STORE nor CLAUDE_KIT_REGISTRY. The Rust filing path refuses the same before it keeps the ticket (kit-store check_fault/test_store.rs), so no waiting file is left for the live service. A test run is known by hooks/lib/under-test.mjs (test file, node --test, their children once the file loads it, which registry.mjs and test-harness.mjs do) or, in Rust, by a binary under deps. Tests: node scripts/kit-bug-test-store.test.mjs failed 3 of 5 before (filed into the fixture registry store), 5 of 5 after; kit-store a_test_run_that_names_no_store_files_nothing_and_keeps_nothing failed before, passed after.

Still open: 56 test files spawn hooks, set no registry and load no kit module that marks the process, so a hook they start is not known to be under test. Their hooks file into the real store only when one crashes or fails open, or through prose-ask, the question audit, q-miss or the orphan reaper; none of those was seen to be spawned directly by them (not checked file by file). Closing it takes one import line of hooks/lib/under-test.mjs in each: the hooks/source-shell-gate*.test.mjs and hooks/legacy/source-shell-gate*.test.mjs files, hooks/legacy/query-gate*.test.mjs, and agent-recipes, build-wrap, claims-release-verb, gate-wiring, git-call-environment, landed-notice, question-gate, shell-copy-target, shell-copy-target-substitution, store-write-gate, ui-pixel-gate, write-batch, legacy/commit-staged-delete, legacy/hand-write-detect-incomplete, legacy/python-stdin-gate, legacy/store-shell-gate, legacy/tree-delete-gate, legacy/upstream-gate-pre-push. One of them, source-shell-gate-script-comments.test.mjs, holds another session's uncommitted edit. Not covered either: cap and t writing straight into a registry project.

Correction to the note above: the count of test files left is 54, not 56.

## History
- [2026-12-28 18:33] (created) bug — A kit test that names no fixture store files into the real one: scripts/kit-bug.mjs kitStoreRoot falls back to the machine registry, so a…
- [2026-12-28 18:33] (landed) aad99dfc Store: a test can file into the real kit store (implements KIT-T2514, KIT-T2511)
- [2026-12-28 18:44] (landed) 91b4c1e3 A test run that names no throwaway store files nothing (implements KIT-T2514)
