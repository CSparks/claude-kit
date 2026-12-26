---
id: KIT-T2372
title: process failure 2026-12-26 road-generator main thread: closing reply sent with bold section labels and a table, over the length ceiling,…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T02:23:12Z
updated: 2026-12-26T05:00:36Z
---

## Description
process failure 2026-12-26 road-generator main thread: closing reply sent with bold section labels and a table, over the length ceiling, without a dry run through q gates reply --draft; prevention: the reply shape reminder already exists, so run the dry run before any closing reply longer than 8 lines

kit-bug-shape: cap:bug:process-failure-2026-12-26-road-generator-main-t:fc63f3b9
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
No code: the closing-reply Stop check already refuses headings and a bold label on its own line, the shape hint on every prompt already says to dry-run the draft (q gates reply --draft), and reply length is a soft nudge by KIT-D189. A table is not checked; refusing one would be a new rule for the maintainer.

Again 2026-12-26 00:18, road-generator main thread: a bold label alone on its line ('Still wrong, and sent back to the car agent:') and 236 words. The prompt-time reminder names this shape and was read. Prevention wanted: the kit agent on this ticket finds why the reminder does not hold, for example a check of the draft before it is shown.

A prevention before display is possible in part: the installed Claude Code 2.1.358 has a MessageDisplay hook event (its own text: fired with each batch of newly completed lines while a reply streams; display-only, the stored message and what the model sees are untouched). A kit hook on it could drop headings and the bold of a label line on screen. It cannot refuse or make the model rewrite. Not built: needs the event in hook-core, a hook, wiring, and a test against the live harness. The Stop check stays as it is.

Decided by the coordinator 2026-12-26: no MessageDisplay hook. It would hide text from the maintainer instead of making the reply right.

## History
- [2026-12-26 02:23] (created) bug — process failure 2026-12-26 road-generator main thread: closing reply sent with bold section labels and a table, over the length ceiling,…
- [2026-12-26 05:00] (status) todo → review
