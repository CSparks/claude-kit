---
id: KIT-T2048
title: orient.test fixtures read the live kit checkout's dispatch ledger: hooks/lib/orient/notices.mjs calls dispatchLine([root, KIT_ROOT]) and…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T21:12:43Z
updated: 2026-12-17T22:14:09Z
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
- [2026-12-17 21:28] (status) todo → doing
- [2026-12-17 22:12] (comment) @claude: Fix: notices.mjs reads the kit's dispatch ledger from kitStoreRoot() (scripts/kit-bug.mjs: CLAUDE_KIT_BUG_STORE, else th (full comment #1 in ## Notes)
### comment #1 [2026-12-17 22:12] @claude
Fix: notices.mjs reads the kit's dispatch ledger from kitStoreRoot() (scripts/kit-bug.mjs: CLAUDE_KIT_BUG_STORE, else the registry's claude-kit project) instead of KIT_ROOT, the checkout or runtime folder the hook runs from. Tests already isolate both (temp registry; orient.test sets CLAUDE_KIT_BUG_STORE to an empty path), so no test reads this PC's ledger; a real session reads D:/dev/claude-kit/.ai/dispatch-outcomes.jsonl through the registry. Under the sealed runtime this reads the live ledger instead of the runtime's publish-time copy of it. New hooks/orient-dispatch-ledger.test.mjs: 2 cases, both fail on the old code (the kit store's proposals missing; the live ledger's line leaking into a fixture with none), both pass now. Real pits orientation from the checkout still prints '!! dispatch: 3 open proposal(s)'. Orient-spawning tests run one per file: 3 fail and failed before today's chain too (export of e8fb9cbb): uat-day (filed KIT-T2058), asked-again and broker/control (filed KIT-T2059).
- [2026-12-17 22:13] (landed) 4362510b orient's dispatch proposals line reads the kit store's ledger, never the checkout the hook runs from (implements KIT-T20
- [2026-12-17 22:14] (status) doing → review
