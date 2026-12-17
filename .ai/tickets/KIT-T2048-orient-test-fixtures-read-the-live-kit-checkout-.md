---
id: KIT-T2048
title: orient.test fixtures read the live kit checkout's dispatch ledger: hooks/lib/orient/notices.mjs calls dispatchLine([root, KIT_ROOT]) and…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T21:12:43Z
updated: 2026-12-17T21:12:43Z
---

## Description
orient.test fixtures read the live kit checkout's dispatch ledger: hooks/lib/orient/notices.mjs calls dispatchLine([root, KIT_ROOT]) and KIT_ROOT is the checkout, so a fixture with no CLAUDE_KIT_LADDER_ROOT prints the machine's '!! dispatch: N open proposal(s)' line (179 bytes in the KIT-T718 case), which changes what the fitter cuts between a checkout and an export

kit-bug-shape: cap:bug:orient-test-fixtures-read-the-live-kit-checkout-:72afa509
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-17 21:12] (created) bug — orient.test fixtures read the live kit checkout's dispatch ledger: hooks/lib/orient/notices.mjs calls dispatchLine([root, KIT_ROOT]) and…
