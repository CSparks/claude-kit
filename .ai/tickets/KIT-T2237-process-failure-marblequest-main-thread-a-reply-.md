---
id: KIT-T2237
title: PROCESS FAILURE (marblequest main thread): a reply said work waits on the maintainer ("If you meant a different repo, say") with no…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: [KIT-T1887]
files: []
supersedes:
superseded_by:
created: 2026-12-24T06:43:13Z
updated: 2026-12-24T06:43:13Z
---

## Description
PROCESS FAILURE (marblequest main thread): a reply said work waits on the maintainer ("If you meant a different repo, say") with no questionnaire

Stop gate prose-ask (KIT-T1151, GG-D088) blocked: If you meant a different repo, say which one.

kit-bug-shape: process-failure:prose-ask:6e959c47-dab7-4796-8eaa-aba79727b01a
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Same family as KIT-T1887 (open: a sentence that addresses the maintainer in a status reply); KIT-T1459 is closed. Root cause: the reminder printed before every reply named only the agent-or-session sentence, not an assumption followed by an invitation to correct it, and the draft was not dry-run. Fix: that reminder (shapeHint, hooks/lib/closing-reply.mjs) now shows the refused shape and the accepted form. The gate is unchanged. Test: hooks/reply-shape-notice.test.mjs, 2 cases failed before, 15 passed after; hooks/closing-reply-gate.test.mjs 58 passed.

## History
- [2026-12-24 06:43] (created) bug — PROCESS FAILURE (marblequest main thread): a reply said work waits on the maintainer ("If you meant a different repo, say") with no…
- [2026-12-24 07:30] (landed) c269729a The pre-reply reminder names the two refused shapes: an invitation to correct an assumption, and a bold section label (i
