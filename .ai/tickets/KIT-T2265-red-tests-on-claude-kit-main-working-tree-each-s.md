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

## History
- [2026-12-24 15:53] (created) bug — Red tests on claude-kit main working tree, each seen without the KIT-T2260 change too except shell-variables-allowlist (not baselined):…
