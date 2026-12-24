---
id: KIT-T2265
title: Red tests on claude-kit main working tree, each seen without the KIT-T2260 change too except shell-variables-allowlist (not baselined):…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T15:53:57Z
updated: 2026-12-24T15:53:57Z
---

## Description
Red tests on claude-kit main working tree, each seen without the KIT-T2260 change too except shell-variables-allowlist (not baselined): hooks/shell-copy-target-dir.test.mjs (ticket line: rm, recursive copy, three sources, child in a subshell), hooks/source-shell-gate-package-install.test.mjs (passes the reported docker npm install), hooks/source-shell-gate-wrapped-runners-pass.test.mjs (passes an escaped substitution), hooks/shell-variables-allowlist.test.mjs (cp stays blocked: test -v forms; also over 160 s). Other sessions hold uncommitted edits under hooks/lib.

kit-bug-shape: cap:bug:red-tests-on-claude-kit-main-working-tree-each-s:f76793c0
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Correction: wrapped-runners-pass, package-install and copy-target-dir were seen failing with script-written-earlier.mjs stashed, but the wrapped-runners-pass run may have still been going when the stash was popped, so treat that one as not baselined. None of its failing cases runs a shell script, so the KIT-T2260 code is not reached.
### comment #1 [2026-12-24 18:35] @claude
Also red on the main working tree: hooks/gate-protocol.test.mjs, 67 passed, 1 failed, seen 2026-12-24 with and without the KIT-T2257 wiring. The failing case was not identified. No fix agent sent: sessions were asked to stop.

Wrap-up: commit a099048f, pushed, NOT published. Causes. (1) package-install: two gate misjudgements of the reported docker command: the long flag --rm read as the delete command, and since 2026-12-18 an exactly read sh -c body counted as one blind piece so its npm install read as the copy tool. (2) copy-target-dir: stale test, KIT-T2130 refuses a script the chain has just copied into place. (3) wrapped-runners-pass: regression of 2026-12-24 grouping work, one new reader lost the rule that an escaped dollar-paren opens nothing. (4) shell-variables-allowlist: a2815ae6 trusted test and bracket outright, so test -v could assign through a subscript; now trusted only with literal operands and no -v. All four fixed; package-install is 5 files (171 cases pass), allowlist 7 files (202 pass), copy-target 59, wrapped-runners-pass 50, on a machine at 90 percent CPU. Neighbours passing: shell-script 118, written-script, grouped-discard, pin-sha-variable-add, code-fed-closed, compound-kit, inert-brackets, inert-grammar, test-pattern. NEXT STEP: run alone on a quiet machine source-shell-gate-wrapped, -wrapped-runners, -wrapped-copies and store-shell-gate tests (each cut off or not run by the time limit), then the remaining source-shell-gate test files, then publish the runtime.
### comment #2 [2026-12-24 18:36] @claude
Also red: scripts/broker/build-contention-run.test.mjs, reported by the KIT-T2267 agent as failing the same way in the runtime published before its change. Cause not established. No fix agent sent: sessions were asked to stop.

## History
- [2026-12-24 15:53] (created) bug — Red tests on claude-kit main working tree, each seen without the KIT-T2260 change too except shell-variables-allowlist (not baselined):…
- [2026-12-24 18:33] (landed) a099048f Fix the four red source-gate test files: a container's --rm is no rm, an escaped substitution runs nothing, test -v is n
- [2026-12-24 18:35] (comment) @claude: Also red on the main working tree: hooks/gate-protocol.test.mjs, 67 passed, 1 failed, seen 2026-12-24 with and without t (full comment #1 in ## Notes)
- [2026-12-24 18:36] (comment) @claude: Also red: scripts/broker/build-contention-run.test.mjs, reported by the KIT-T2267 agent as failing the same way in the r (full comment #2 in ## Notes)
