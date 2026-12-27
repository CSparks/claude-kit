---
id: KIT-T2439
title: process failure (marblequest main thread, 2026-12-27): a closing reply went out with bold section labels and was blocked by closing-reply.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T17:51:16Z
updated: 2026-12-27T18:48:49Z
---

## Description
process failure (marblequest main thread, 2026-12-27): a closing reply went out with bold section labels and was blocked by closing-reply. Root cause: the reply was sent without the q gates reply --draft dry run, and the per-prompt shape note says a bold label on its own line is a heading but not that a bold label opening a list is one too. Prevention: name that form in the per-prompt note.

kit-bug-shape: cap:bug:process-failure-marblequest-main-thread-2026-12-:e807557c
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in 756035c7: the per-prompt note names a bold label that opens a list as a heading and shows the plain sentence that passes. Test: hooks/reply-shape-notice.test.mjs, 18 passed; hook-reply-rules files 2 passed.

## History
- [2026-12-27 17:51] (created) bug — process failure (marblequest main thread, 2026-12-27): a closing reply went out with bold section labels and was blocked by closing-reply.
- [2026-12-27 18:48] (status) todo → review
