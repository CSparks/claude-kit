---
id: KIT-T2479
title: q server gives no answer in 20 s on nearly every call under load (2026-12-27 22:00-23:00Z): it serves one query at a time for every…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T23:07:59Z
updated: 2026-12-27T23:33:26Z
---

## Description
q server gives no answer in 20 s on nearly every call under load (2026-12-27 22:00-23:00Z): it serves one query at a time for every session on the machine, so each q call costs 20 s and then answers in-process

kit-bug-shape: cap:bug:q-server-gives-no-answer-in-20-s-on-nearly-every:120ae5e4
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
**Cause: one search that never ended, not load and not the one-at-a-time queue.** At 2026-12-27 21:58:59Z a road-generator agent sent `q code "derive.*\n(///.*\n)*pub enum Surface" -U --path rapid-game/rust/world/towns/rg-buildings/src -A 2`. With `-U` a `.` also matches a newline, so the nested repeat backtracks without practical end. The query limit was read only between files, never inside a match. Repeated in a process of its own with a 5 s limit, the same search still ran at 40 s.

The resident server (pid 25992, started 15:22:50 local from runtime 598a9ba6) sat in it from about 22:00Z: 5.23 s of processor time in 5 s, no reads, 5061 s in all. Every later request waited behind it, a stop or restart too, so a publish could not replace it: all versions shared one address.

**Fix**
- The matching step (scripts/q-match.mjs) runs under a limit that ends it inside a match. The STOPPED line names the file.
- The server hands a search back to its caller after 3 s of matching; the caller runs it in its own process under the 60 s limit.
- The server's address includes the kit folder, so a stuck server of one published kit cannot block another.
- A second thread ends a server that works on one request for 5 minutes, whatever the cause.

**Measured** with the processor at about 97%: first search of three real projects 347 to 536 ms, second 64 to 316 ms; the runaway search was handed back after 4.3 s and six searches behind it all answered, the last after 11.9 s.

Tests: q-time-limit 7, q-server 8, code-index 34, q-multiline 16 passed, q-gaps exit 0. q-server-windowshide fails on lines this change did not touch.

## History
- [2026-12-27 23:08] (created) bug — q server gives no answer in 20 s on nearly every call under load (2026-12-27 22:00-23:00Z): it serves one query at a time for every…
- [2026-12-27 23:31] (comment) @claude: Measured 2026-12-27 23:30Z: the resident server (runtime 598a9ba6, started 15:22 local) had used 5189 CPU seconds and 6. (full comment #1 in ## Notes)
### comment #1 [2026-12-27 23:31] @claude
Measured 2026-12-27 23:30Z: the resident server (runtime 598a9ba6, started 15:22 local) had used 5189 CPU seconds and 6.5 s of 8 s while sampled. In-process without it: claude-kit 1.6 s; road-generator 21 s the first time and 3 s the second, so one slow root holds every session's queue past the 20 s client wait. Another writer has uncommitted work on q-server.mjs, q-server-proto.mjs and q-time-limit.mjs (hand-back, hung watch); left to them, nothing changed here.
- [2026-12-27 23:33] (status) todo → review
