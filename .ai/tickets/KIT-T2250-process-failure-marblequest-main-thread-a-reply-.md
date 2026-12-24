---
id: KIT-T2250
title: PROCESS FAILURE (marblequest main thread): a reply said work waits on the maintainer ("tell me") with no questionnaire
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: [KIT-T1887]
files: []
supersedes:
superseded_by:
created: 2026-12-24T08:32:10Z
updated: 2026-12-24T08:32:10Z
---

## Description
Stop gate prose-ask (KIT-T1151, GG-D088) blocked: That session will tell me when the agent stops, and then I'll merge, recheck and push.

kit-bug-shape: process-failure:prose-ask:6e959c47-dab7-4796-8eaa-aba79727b01a
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Same family as KIT-T1887 (tell me about an agent is named there and in the contract scan list). Root cause: the pre-reply reminder said a sentence about a session names who acts but did not show the refused phrase. Fix: it now shows the refused sentence and the accepted form. Gate unchanged. Test: hooks/reply-shape-notice.test.mjs, 1 case failed before, 17 passed after; hooks/closing-reply-gate.test.mjs 58 passed.

## History
- [2026-12-24 08:32] (created) bug — PROCESS FAILURE (marblequest main thread): a reply said work waits on the maintainer ("tell me") with no questionnaire
