---
id: KIT-T2527
title: capability-stale-notice costs 0.5 to 1.4 s on the first prompt after any claude-kit commit: the committed capability table is read through…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T00:42:07Z
updated: 2026-12-29T00:48:05Z
---

## Description
capability-stale-notice costs 0.5 to 1.4 s on the first prompt after any claude-kit commit: the committed capability table is read through git show again because the kept text is keyed on HEAD; the start-up read-ahead covers only a service start

kit-bug-shape: cap:bug:capability-stale-notice-costs-0-5-to-1-4-s-on-th:2c5fb207
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed ae94b00f: the service look (every 5 s) reads the capability table again when the kit checkout commit moved, so the prompt finds it read. read_ahead test: after a commit to another file the next prompt starts 0 programs (2 without the change), a changed table is noticed on the very next prompt with no look between; 3 passed. A prompt within about 5 s of a commit can still pay for the read. Published ae94b00f, service answers, no notice. Live cost after a commit not yet seen.

## History
- [2026-12-29 00:42] (created) bug — capability-stale-notice costs 0.5 to 1.4 s on the first prompt after any claude-kit commit: the committed capability table is read through…
- [2026-12-29 00:46] (landed) ae94b00f Read the capability table again in the background when the kit checkout's commit moves (implements KIT-T2527)
- [2026-12-29 00:48] (status) todo → review
