---
id: KIT-T2685
title: Process failure (KIT-T2680 writer, twice on 2026-12-31): hook-commit-gate did not compile for some minutes because one batch held a Write…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T19:20:13Z
updated: 2026-12-31T19:31:14Z
---

## Description
Process failure (KIT-T2680 writer, twice on 2026-12-31): hook-commit-gate did not compile for some minutes because one batch held a Write of a file that others depend on together with the edits of those others. The Write was turned down (File has not been read yet: the file was committed or read only through q lines since), the dependent edits landed. Root cause: q lines does not count as a Read for the harness, and nothing links the calls of a batch. Prevention wanted: the edit hook, on an edit that names a module or item the crate lacks on disk, says so before it lands; until then a Write over an existing file goes alone after a fresh Read, dependent edits after it.

kit-bug-shape: cap:bug:process-failure-kit-t2680-writer-twice-on-2026-1:b4700410
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Done: 001acae1 (kit-store, one added field) and the commit after it in hook-holder-beat. The hold of the later edits of a message (KIT-T2564) knew only its own refusals; now every failed call ahead in the message counts, read from the transcript: turned down by the harness, by another check, or with an old text that is not there. The refusal lists the files to send again together. Another crate, a file no build reads and files under target/ go through. Tests: one_message 20 (red before), batch_over, removal, one_writer and the three budget tests 27, broken-crate-notice batch 5 passed. Limits: an edit that landed before the refused one stays; a dependent edit in another crate goes through; a call the transcript does not hold yet is not held. Live only after a publish.

## History
- [2026-12-31 19:20] (created) bug — Process failure (KIT-T2680 writer, twice on 2026-12-31): hook-commit-gate did not compile for some minutes because one batch held a Write…
- [2026-12-31 19:31] (landed) 2eafcc5d An edit refused by the harness or another check holds back the later ones of its crate (implements KIT-T2685)
- [2026-12-31 19:31] (status) todo → review
