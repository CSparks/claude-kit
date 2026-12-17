---
id: KIT-T2038
title: orphan-shells warns about a background shell that has already ended (regression of KIT-T834): 2026-12-17 13:59, pits-compression session…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T19:59:37Z
updated: 2026-12-17T20:07:47Z
---

## Description
orphan-shells warns about a background shell that has already ended (regression of KIT-T834): 2026-12-17 13:59, pits-compression session f14cdc59, shell b6vhj0t83, 'unverified: no pid known'; its output last changed 13:17:07 and TaskStop says 'No task found with ID', so the warning cannot be cleared. Suspected, not checked: a shell with no known pid and no end marker in its output is counted as live.

kit-bug-shape: cap:bug:orphan-shells-warns-about-a-background-shell-tha:a6ae8182
first seen in pits-compression. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: b6vhj0t83 was no background shell. It was a foreground Bash call of the session (t decide, started 19:16:35 UTC, returned 19:17:09 with its output in the transcript). The harness backs every foreground call with a task output file and deletes it when the call returns (three empty files of running calls seen and gone within a minute); this one was left behind with no end marker, likely because a message from Chris arrived during the call (it rides in the same entry as the result; not proven). Nothing in any transcript links the task id to the call, so the check knew no command and listed it unverified. KIT-T834 covered failed and lost background tasks, not a foreground call's leftover file. Fix: orphan-verify reads the foreground calls the session and subagent transcripts show returning (not started in or moved to the background) and drops a row whose file holds exactly that call's output (trimmed), began within 60 s of the call and was not written after it returned. A shell still written after a matching call returned, or holding output no returned call printed, stays listed. Checked on the real session: the one candidate (b6vhj0t83) is dropped. Not checked: a leftover foreground file with empty output cannot be matched and stays listed until its 2 h silence rule; an output over 4 MB is not read.

## History
- [2026-12-17 19:59] (created) bug — orphan-shells warns about a background shell that has already ended (regression of KIT-T834): 2026-12-17 13:59, pits-compression session…
- [2026-12-17 19:59] (status) todo → doing
- [2026-12-17 20:07] (status) doing → review
