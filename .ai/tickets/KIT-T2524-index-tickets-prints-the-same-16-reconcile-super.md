---
id: KIT-T2524
title: index-tickets prints the same 16 reconcile-supersede changes on every run: KIT-T816 supersedes several tickets but supersedes is one…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T00:01:26Z
updated: 2026-12-29T00:01:26Z
---

## Description
index-tickets prints the same 16 reconcile-supersede changes on every run: KIT-T816 supersedes several tickets but supersedes is one value, so the reciprocal pass never converges and reports changes it does not write

kit-bug-shape: cap:bug:index-tickets-prints-the-same-16-reconcile-super:b5361288
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: the reciprocal pass set the newer ticket's one supersedes value once per retired ticket; the last pair equalled the value already in the file, so 16 changes were reported and none written. The 16 checked: each was already status superseded with superseded_by KIT-T816, retired into it on purpose (KIT-T816 History 2026-11-01 and commit 0b1b9824), so no wrong link. Fix 40c65e4f: a newer ticket keeps the supersedes it names. Test scripts/reconcile-supersede.test.mjs (failed before, 4 passed); db-cache 66, index-tickets 34, t-link 34. A run on this store now reports nothing.

## History
- [2026-12-29 00:01] (created) bug — index-tickets prints the same 16 reconcile-supersede changes on every run: KIT-T816 supersedes several tickets but supersedes is one…
- [2026-12-29 00:01] (landed) 96c55069 Store: live prompt times, the board rebuild cost and a non-converging supersede report (implements KIT-T2386, KIT-T2510,
- [2026-12-29 00:04] (landed) 40c65e4f A ticket that retires several keeps the one it names, and a consistent store reports nothing (implements KIT-T2524)
