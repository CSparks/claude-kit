---
id: KIT-T2516
title: store-shell-write (PostToolUse) flagged a call whose only store write was 't notes MAR-T077 "$(< target/t77-notes.md)" && q code ...
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: [KIT-T2388]
files: []
supersedes:
superseded_by:
created: 2026-12-28T19:28:15Z
updated: 2026-12-28T19:28:15Z
---

## Description
store-shell-write (PostToolUse) flagged a call whose only store write was 't notes MAR-T077 "$(< target/t77-notes.md)" && q code ... --dir .ai/tickets/<ticket>' in marblequest, 2026-12-28: it named the ticket and tickets/INDEX.md and said to undo, though t itself wrote both. Same shape as KIT-T2388 (in review), recurred. Root: the detector does not credit writes to the t verb in this command form. Needs a fix agent.

kit-bug-shape: cap:bug:store-shell-write-posttooluse-flagged-a-call-who:a8aa8915
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause, not the one KIT-T2388 had (that was a script named through a variable): the line cutter in tree-changes/src/segments.rs read the '<' of $(< file) as a command word, so the call counted as unlisted and every store change in it was named by hand. '<' and the file behind it are now read as input, no word; '<(' and '<>' are read as before. Tests: hook-hand-write-detect hand_write a_verb_that_takes_its_text_from_a_file_is_still_that_verb failed before, passes after; a_hand_write_that_reads_a_file_through_the_shell_is_still_named passes before and after (7 hand-write forms). Not changed: node .../t.mjs with a $( ) argument still counts as unlisted, since the script form takes no worked-out word.

Closed for every spelling by 5eae8bba and 87bed244 (published): the store verbs record each file's state before and after, and the check compares the file with those records instead of reading the command. This note was written live as the reported form, t notes with its text read from a file, then a q call naming the store.

## History
- [2026-12-28 19:28] (created) bug — store-shell-write (PostToolUse) flagged a call whose only store write was 't notes MAR-T077 "$(< target/t77-notes.md)" && q code ...
- [2026-12-28 19:40] (landed) 1f6d0476 A file read through '<' is no command, so a verb that takes its text that way is still that verb (implements KIT-T2516)
- [2026-12-28 19:42] (landed) 29e797ef Store: record the landing of the file-read fix (implements KIT-T2516)
- [2026-12-28 20:54] (landed) 5eae8bba The store's verbs record what they write, so a shell call is judged by the file and not its spelling (implements KIT-T25
- [2026-12-28 21:03] (landed) 42b24cce Store: record the store-write fix, written through the forms that were reported (implements KIT-T2518, KIT-T2516, KIT-T2
