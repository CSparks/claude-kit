---
id: KIT-T2251
title: git-pull-hydrate check hydrate threw and was skipped: database is locked
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: [KIT-T487]
files: []
supersedes:
superseded_by:
created: 2026-12-24T08:36:39Z
updated: 2026-12-24T08:58:56Z
---

## Description
Error: database is locked
    at Object.run (file:///C:/Users/Chris%20Sparks/.claude/claude-kit-runtime/933a8d13/scripts/db-engine.mjs:53:52)
    at deleteItemRows (file:///C:/Users/Chris%20Sparks/.claude/claude-kit-runtime/933a8d13/scripts/hydrate-db.mjs:279:6)
    at hydrate (file:///C:/Users/Chris%20Sparks/.claude/claude-kit-runtime/933a8d13/scripts/hydrate-db.mjs:393:13)

kit-bug-shape: gate-check-error:git-pull-hydrate:hydrate
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause, in the one cache writer (scripts/hydrate-db.mjs) that every session, hook and q shares: it opened the cache with no busy timeout, and it began a deferred transaction, read the manifest, then deleted. SQLite does not run the busy wait on that read-to-write upgrade, so a timeout alone stays red (checked: with BEGIN in place of BEGIN IMMEDIATE the new test fails). Also found: a lock met while reading the schema version was taken for an old schema and the cache was deleted. Fix: stat, diff and parse run before any transaction (scripts/hydrate-sync.mjs); a sync with nothing to write takes no lock; otherwise BEGIN IMMEDIATE, re-check each file under the lock, apply. Default wait is the q lock budget (10 s); q's read path passes 0 and keeps its 750 ms retry; a t or cap write-through waits at most 750 ms. Which process held the lock at 08:36 UTC: not checked, nothing records it. Writers of workflow.db are this function's callers: git-pull-hydrate, hydrate-cache, ingest-data, t and cap write-through, triage apply, and q refreshing a stale cache. KIT-T487 and KIT-T2072 are the read path and the code index, not this writer. Tests: scripts/hydrate-lock.test.mjs (a second process holds the lock) failed 2 of 4 before, passes 4 of 4; q-lock 6/0 (once 3284 ms against its 3000 ms bound at 91% CPU, then three clean runs), cap-receipt 8/0, db-cache 66/0, hydrate-at-source 9/0, git-pull-hydrate 18/0, hydrate-cache 4/0, store-guard 10/0, db-parity 21/0, q, q-fts, q-open exit 0.

Correction: the 750 ms limit on a t or cap write-through holds for the write itself (writeItemFile). t.mjs also calls hydrate after indexing the board (line 315) with the default wait, so a t command can wait up to 10 s on a held lock. Fixed in 54e6c676 (published). Also run after the commit: ingest-data 10/0, q-time-limit 4/0, t 113/0, triage exit 0.

## History
- [2026-12-24 08:36] (created) bug — git-pull-hydrate check hydrate threw and was skipped: database is locked
- [2026-12-24 08:58] (status) todo → review
