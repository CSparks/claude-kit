---
id: KIT-T2572
title: hook holder-beat in excess on PreToolUse (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
type: bug
status: superseded
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by: KIT-T2355
created: 2026-12-29T16:11:17Z
updated: 2026-12-29T16:29:23Z
---

## Description
Review the cause at once: what drives the runs, or what makes them slow, and remove it.

Limit passed (time): at least 5 runs in 5 minutes, and half of all, passed the time budget.
Driven by: session bd9db1e2-13d0-4110-b876-1b6283c30293, a4db8605bd1182759, Edit.
Every hook's times: hook-service --times

holder-beat: 5 runs in the last 5 minutes, 5 over the time budget, 4 over the program budget, 8 programs started. Peak minute 2026-12-29T16:11:00.000Z: 4 runs, most by session bd9db1e2-13d0-4110-b876-1b6283c30293, a4db8605bd1182759, Edit. Slowest: 490 ms at 2026-12-29T16:11:13.161Z (session bd9db1e2-13d0-4110-b876-1b6283c30293, a4db8605bd1182759, Edit); 202 ms at 2026-12-29T16:11:16.791Z (session bd9db1e2-13d0-4110-b876-1b6283c30293, a4db8605bd1182759, Edit); 201 ms at 2026-12-29T16:11:14.735Z (session bd9db1e2-13d0-4110-b876-1b6283c30293, a4db8605bd1182759, Edit).

kit-bug-shape: hook-excess:time:holder-beat
first seen. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: the slow and program-starting runs are refusals of a file another writer changed (KIT-T1114), about 150-500 ms and 2 git calls (diff, ls-files) each; 2 per refused run since 28 18:47 local, before the message-holding changes, so those did not add the programs. The burst of nine (16:11Z) happened because the message hold (KIT-T2565/T2564/T2571) was not firing: the harness writes a call to the transcript after the hook has judged it, so the refused call named no message and no mark was written; two edits of stock/crates.rs of that message then landed and the agent had to revert them. Fix: a message is told by the newest api-request entry (on disk long before): a mark holds until a later request, ids decide where a harness notes none; a finished mark is deleted. An uncommitted verdict is kept while HEAD, size and mtime stand, so a repeated refusal starts 0 programs (never a clean verdict). Passed runs: holder-beat/pre-write median ratio 2.1 (00:08-07:29), 2.5 (07:29-09:26), 3.2 (09:26-10:30 local), cause not established: an edit with marks standing or over measured the same 18 ms in a release probe.

## History
- [2026-12-29 16:11] (created) bug — hook holder-beat in excess on PreToolUse (time): at least 5 runs in 5 minutes, and half of all, passed the time budget
- [2026-12-29 16:29] (status) superseded → review
- [2026-12-29 16:29] (status) superseded → superseded
