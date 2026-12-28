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

Servers a test starts (q server, web UI and its successor, the non-Windows broker) now drop the test mark, so they keep filing for every session (unmarked, hooks/lib/under-test.mjs).

The 54 test files that can still start a hook not known to be under test (static scan, a lower bound: it skips any file that mentions either variable or a harness, files not named *.test.mjs and Rust tests): hooks/{agent-recipes,build-wrap,claims-release-verb,gate-wiring,git-call-environment,landed-notice,question-gate,seed-choice-gate,shell-copy-target-substitution,shell-copy-target,store-write-gate,ui-pixel-gate,write-batch,source-shell-gate}.test.mjs; hooks/source-shell-gate-{ambiguity-message,brace-copy,builds-run-quoted-path,builds-run,code-fed-closed,code-route,grouped-discard,heredoc-code,inline-fetch,inline-unfed,powershell-params,quoted-code,script-comments,script-run,shell-script,ssh-remote,store-prose,variable-leader}.test.mjs; hooks/legacy/{commit-staged-delete,compat-run,hand-write-detect-incomplete,python-stdin-gate,query-gate-pipes,query-gate-tool,query-gate-variables,query-gate,store-shell-gate,tree-delete-gate,upstream-gate-pre-push}.test.mjs; hooks/legacy/source-shell-gate-{asked-prose,chained,copy-variable,delete,directory-delete,escapes,git-gaps,heredoc-cwd,incomplete,main-restore,main-thread,stash-remedy,vendor}.test.mjs; also scripts/broker/detached-run.test.mjs and scripts/{comments,decision-supersede,q-closed,q-open}.test.mjs, which reach kit code without loading the mark only if their imports do not load registry.mjs.

Disregard the file list in the note above, it was written by hand and names files the scan does not. The scan's own output, rerun after the server change: hooks/agent-recipes.test.mjs hooks/build-wrap.test.mjs hooks/claims-release-verb.test.mjs hooks/gate-wiring.test.mjs hooks/git-call-environment.test.mjs hooks/landed-notice.test.mjs hooks/legacy/commit-staged-delete.test.mjs hooks/legacy/hand-write-detect-incomplete.test.mjs hooks/legacy/python-stdin-gate.test.mjs hooks/legacy/query-gate-pipes.test.mjs hooks/legacy/query-gate-tool.test.mjs hooks/legacy/query-gate-variables.test.mjs hooks/legacy/query-gate.test.mjs hooks/legacy/source-shell-gate-asked-prose.test.mjs hooks/legacy/source-shell-gate-chained.test.mjs hooks/legacy/source-shell-gate-copy-variable.test.mjs hooks/legacy/source-shell-gate-delete.test.mjs hooks/legacy/source-shell-gate-directory-delete.test.mjs hooks/legacy/source-shell-gate-escapes.test.mjs hooks/legacy/source-shell-gate-git-gaps.test.mjs hooks/legacy/source-shell-gate-heredoc-cwd.test.mjs hooks/legacy/source-shell-gate-incomplete.test.mjs hooks/legacy/source-shell-gate-main-restore.test.mjs hooks/legacy/source-shell-gate-main-thread.test.mjs hooks/legacy/source-shell-gate-stash-remedy.test.mjs hooks/legacy/source-shell-gate-vendor.test.mjs hooks/legacy/store-shell-gate.test.mjs hooks/legacy/tree-delete-gate.test.mjs hooks/legacy/upstream-gate-pre-push.test.mjs hooks/question-gate.test.mjs hooks/shell-copy-target-substitution.test.mjs hooks/shell-copy-target.test.mjs hooks/source-shell-gate-ambiguity-message.test.mjs hooks/source-shell-gate-brace-copy.test.mjs hooks/source-shell-gate-builds-run-quoted-path.test.mjs hooks/source-shell-gate-builds-run.test.mjs hooks/source-shell-gate-code-fed-closed.test.mjs hooks/source-shell-gate-code-route.test.mjs hooks/source-shell-gate-grouped-discard.test.mjs hooks/source-shell-gate-heredoc-code.test.mjs hooks/source-shell-gate-inline-fetch.test.mjs hooks/source-shell-gate-inline-unfed.test.mjs hooks/source-shell-gate-powershell-params.test.mjs hooks/source-shell-gate-quoted-code.test.mjs hooks/source-shell-gate-script-comments.test.mjs hooks/source-shell-gate-script-run.test.mjs hooks/source-shell-gate-shell-script.test.mjs hooks/source-shell-gate-ssh-remote.test.mjs hooks/source-shell-gate-store-prose.test.mjs hooks/source-shell-gate-variable-leader.test.mjs hooks/source-shell-gate.test.mjs hooks/store-write-gate.test.mjs hooks/ui-pixel-gate.test.mjs hooks/write-batch.test.mjs

The remaining test files are covered. Every test file that starts programs and names no store now loads hooks/lib/under-test.mjs: six shared modules load it (legacy/lib/hook-file, lib/shell-source-write, checkout-holder, shell-copy-target, build-wrap, paths) and 46 test files import it directly. That covers source-shell-gate-script-comments.test.mjs without editing it. scripts/test-files-marked.test.mjs fails when such a file does not load it (358 files start programs). Limit: a file that mentions a store variable or isolatedEnv or a -harness module is taken to name its store; its spawns are not checked one by one. cap and t writing straight into a registry project are still not covered.

## History
- [2026-12-28 18:33] (created) bug — A kit test that names no fixture store files into the real one: scripts/kit-bug.mjs kitStoreRoot falls back to the machine registry, so a…
- [2026-12-28 18:33] (landed) aad99dfc Store: a test can file into the real kit store (implements KIT-T2514, KIT-T2511)
- [2026-12-28 18:44] (landed) 91b4c1e3 A test run that names no throwaway store files nothing (implements KIT-T2514)
- [2026-12-28 18:45] (landed) 4b006af9 Store: record the landing of the test-store refusal (implements KIT-T2514)
- [2026-12-28 18:51] (landed) 218d5cae A server a test starts keeps filing: it drops the test mark (implements KIT-T2514, KIT-T2515)
- [2026-12-28 18:53] (landed) 7076e85f Store: record the landing of the server mark drop (implements KIT-T2514, KIT-T2515)
- [2026-12-28 19:08] (landed) 19bcd27f Every test file that starts programs is marked as a test, and a check holds new ones to it (implements KIT-T2514)
