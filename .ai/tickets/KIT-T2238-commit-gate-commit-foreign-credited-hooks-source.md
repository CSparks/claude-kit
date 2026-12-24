---
id: KIT-T2238
title: commit-gate commit-foreign credited hooks/source-shell-gate-test-pattern.test.mjs, a file one agent of session 25829941 created with Write…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: [hooks/tool-write-record.mjs, hooks/commit-foreign-credit.test.mjs]
supersedes:
superseded_by:
created: 2026-12-24T06:45:34Z
updated: 2026-12-24T08:07:32Z
---

## Description
commit-gate commit-foreign credited hooks/source-shell-gate-test-pattern.test.mjs, a file one agent of session 25829941 created with Write and did not change after 23:49, to live session 6e959c47 from D:/dev/marblequest with last write 0 min ago, refusing its commit about 50 minutes later; same family as KIT-T666 and KIT-T1912

kit-bug-shape: cap:bug:commit-gate-commit-foreign-credited-hooks-source:bd8aec84
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause. Record: the swrites ledger of session 6e959c47 for this checkout, line 5 (path hooks/source-shell-gate-test-pattern.test.mjs), appended by hooks/shell-writes.mjs:165-166 (dirty file, mtime at or after the call start, no accepted-write entry yet). The Write's pre-write was ended at its 15000 ms limit, so no prediction was recorded; the PostToolUse recorder landed the entry 15 s after the file. By elimination (ledger records carry no time) the crediting call was that session's subagent running 'cd /d/dev/claude-kit && q code ...' from 23:48:26 to 23:49:59. The confirmed entry carries no clean mark, so lib/live-claims.mjs (KIT-T948) could not void the claim. Fix: hooks/tool-write-record.mjs records the Write's content prediction for a file the Write created; test hooks/commit-foreign-credit.test.mjs. The hand-write side of the same late record is KIT-T2212; KIT-T735, KIT-T1541 and KIT-T1935 are that side too. Residual: an Edit whose pre-write was ended records no prediction, so a claim over it still holds.

Second residual: a Write over an EXISTING file whose pre-write was ended records no prediction either, so it stays refused (pinned by the test); with a completed pre-write claim-release already releases that Write. The fix releases nothing the gate did not release before: it restores, for created files only, the prediction a completed pre-write records, hashed from the Write's content and not from the disk. Live check after publish 33b25e75: a real Write left the prediction and the confirmed entry 3 ms apart. KIT-T2247 is not a duplicate of KIT-T1945, which records that hooks other than hand-write-detect fail open at their limit.

## History
- [2026-12-24 06:45] (created) bug — commit-gate commit-foreign credited hooks/source-shell-gate-test-pattern.test.mjs, a file one agent of session 25829941 created with Write…
- [2026-12-24 06:49] (landed) 63c74346 Record the three landings and the misattributed test file (implements KIT-T2221, KIT-T2233, KIT-T2234, KIT-T2238)
- [2026-12-24 08:07] (files) set 2 paths, list now 2
- [2026-12-24 08:07] (comment) @claude: Test: node hooks/commit-foreign-credit.test.mjs 9 passed (1 failed before the fix); commit-foreign-*, claim-release*, commit-agent-claims and commit-gate test files all pass.
- [2026-12-24 08:07] (status) todo → review
- [2026-12-24 08:08] (landed) 8914f3a0 A file a Write created is not held for a session whose shell call only overlapped it (implements KIT-T2238)
- [2026-12-24 08:12] (landed) ce47bfc5 Ticket: the landing line, the residuals and the links (implements KIT-T2238, KIT-T2247)
