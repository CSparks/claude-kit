---
id: KIT-T2255
title: Closing reply after a landing had no accepted 'To try:' line: the coordinator wrote the listening step as prose and skipped the draft…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T09:30:16Z
updated: 2026-12-24T09:32:55Z
---

## Description
Closing reply after a landing had no accepted 'To try:' line: the coordinator wrote the listening step as prose and skipped the draft check; the reminder shown before each reply does not name the accepted leads. Root cause: the reminder omits the landing line that land-alert requires.

kit-bug-shape: cap:bug:closing-reply-after-a-landing-had-no-accepted-to:c7d7535a
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Gate unchanged. The landed-since-last-reply notice (hooks/lib/landed-since-reply.mjs, shown only when a commit landed) now names the test line the landing alert accepts, built from the alert's own lead list, plus [no-test: <reason>]. Test: hooks/landed-notice.test.mjs failed 1 before, all pass after.

## History
- [2026-12-24 09:30] (created) bug — Closing reply after a landing had no accepted 'To try:' line: the coordinator wrote the listening step as prose and skipped the draft…
- [2026-12-24 09:32] (status) todo → review
