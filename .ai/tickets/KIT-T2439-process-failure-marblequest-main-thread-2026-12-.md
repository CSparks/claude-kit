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

2026-12-30, marblequest main thread: happened again. A reply relaying an analysis went out with bold label lines as headings and without a dry run; the Stop check closing-reply refused it. Prevention to build with the Rust q gates (KIT-T2574): the reply reminder at prompt time names bold label lines before a relayed report too.

2026-12-30: a landing reply gave the try-it step as a sentence ('You can try this in the next playable copy: ...') without the accepted lead 'To try:'. The landing check stopped it. Same shape: the closing reply was not dry-run with q gates reply --draft. Prevention asked of the commands agent already: run the reply check on the draft by itself.

2026-12-30, done in 32515008 and b26aac20 (with KIT-T2574): the landing receipt and the landing block quote the accepted form, "To try: <step>" as a line of its own, or "[no-test: <reason>]"; the reminder before each reply says the heading rule holds for a relayed report too; `q gates reply --draft` judges with the live checks themselves, on the caller's own session, and a test holds its list to every wired Stop check and rider (KIT-T2159). No check was loosened. Tests: hook-reply-rules receipt_lines 1, files 2; hook-receipt-note port 2; hook-land-alert parity 12; reply-shape-notice 18; kit-gates drafts 9 passed.

Proposal, not built: catch a reply that was never dry-run. Claude Code has no event between writing a reply and its end, so nothing can stop it before it is shown; Stop is the first look. Two steps come before it:
1. A dry run that passes leaves the draft's digest in the kit's private folder, for this session and turn.
2. Where a reply is due that the checks often refuse (after a commit's receipt, and after an agent's report comes back), the note at that moment says no draft has passed yet this turn, and names the command. It is silent once a digest is there.
A Stop refusal then also says whether the refused text had passed a dry run, so a draft edited after its pass is told from one never tried. Cost: one small file a dry run and one read at those two moments.

## History
- [2026-12-27 17:51] (created) bug — process failure (marblequest main thread, 2026-12-27): a closing reply went out with bold section labels and was blocked by closing-reply.
- [2026-12-27 18:48] (status) todo → review
