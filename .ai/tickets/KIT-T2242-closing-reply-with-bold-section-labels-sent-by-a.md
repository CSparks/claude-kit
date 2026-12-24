---
id: KIT-T2242
title: closing reply with bold section labels sent by a coordinator that did not run q gates reply --draft first (marblequest, 2026-12-24);…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: [KIT-T2237]
files: []
supersedes:
superseded_by:
created: 2026-12-24T07:26:42Z
updated: 2026-12-24T07:26:42Z
---

## Description
closing reply with bold section labels sent by a coordinator that did not run q gates reply --draft first (marblequest, 2026-12-24); second closing-reply failure in one session, same root cause as KIT-T2237: nothing makes the draft check happen before the reply

kit-bug-shape: cap:bug:closing-reply-with-bold-section-labels-sent-by-a:d26b7246
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed with KIT-T2237 in one change. The reminder printed before every reply now names both refused shapes: an assumption followed by an invitation to correct it, and a bold section label on its own line. Test: hooks/reply-shape-notice.test.mjs, 1 label case failed before, 16 passed after. No hook runs before assistant text is written, so the check cannot be forced ahead of sending (the warn-only nudge is KIT-T1927).

## History
- [2026-12-24 07:26] (created) bug — closing reply with bold section labels sent by a coordinator that did not run q gates reply --draft first (marblequest, 2026-12-24);…
- [2026-12-24 07:30] (landed) c269729a The pre-reply reminder names the two refused shapes: an invitation to correct an assumption, and a bold section label (i
