---
id: KIT-T1747
title: PROCESS FAILURE (groovegrid): a questionnaire reached the maintainer with no plain summary above it as reply text ("Close app")
type: bug
status: done
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-04T01:23:30Z
updated: 2026-12-04T01:37:14Z
fixed_commit: 6373d268
---

## Description
question-brief audit (KIT-D153, KIT-D182): 45 words in 1 block(s), kinds narration

kit-bug-shape: process-failure:question-brief:9656d013-8b96-4093-9452-dfc28c6892f9
first seen in groovegrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Finding: whether prose above a tool call is stored as text or as a narration rewrite is NOT in the writing session's control.
- Live probe (the fix agent in GrooveGrid session 9656d013): about 157 words, then about 140 words (a decision summary with bullets), each written as reply text directly above a Bash call, were stored as one narration block of 20 and of 63 words, rewritten in first person. Earlier messages of the same agent were stored as text.
- Close app (transcript 9656d013, lines 1379-1381) and Chair / Save (lines 403-405) are identical on disk: empty thinking, one narration block (thinkingDisplay updates, staysIfReplyIsCut true), the call; both after a silent_turn_reminder. A status line and a shortened summary cannot be told apart, and the original is not stored (KIT-T1467).
- Census since 2026-11-21T16:00 (GrooveGrid, road-generator, dirt-empire, claude-kit, subagents included): no predictor the writer controls. Position: after a tool result, 52 asks text vs 90 narration; turn openers 4 of 4 text. Reminder: 1 text vs 5 narration after it, 55 vs 85 without. Session mode: text above a tool call keeps appearing after a session's first narration (4695 such messages vs 2280 narration). Prose with no hidden thinking before it is text 1500 of 1546; after thinking 1794 of 2553. Narration and text never share a message (0 of 252 narration messages), and narration is capped short (max 81 words; text up to 928). Closing replies (no tool call) are text 5609 of 5611.

Fix: the audit cannot judge what the session wrote (it is not stored), and exempting narration-only would also pass a real status line, so detection and the KIT-D182 filing stay. Changed: the audit report, the filed title, BRIEF_RULE, q gates question, the global protocol and /decide no longer tell the writer to pick "reply text, not commentary". A narration-only report says the writer does not choose the form and gives a remedy that lands: restate the whole summary in the turn's closing reply (stored whole) and say whether his answer still holds. A missing or short reply-text summary keeps the re-ask remedy. Open for the coordinator: whether a narration-only summary should still be filed under KIT-D182, since no session can prevent it.
Answer to the open question (KIT-T1749): a narration-only case is no new ticket. This ticket anchors the recurrence key below; the question-brief audit appends one (recurrence) line to it per case (date, project, session, questionnaire header, word count), whatever its status, and files a new ticket only when no ticket carries the key. Detection, the report and the closing-reply remedy are unchanged.

kit-bug-recurrence: process-failure:question-brief:narration-only

## History
- [2026-12-04 01:23] (created) bug — PROCESS FAILURE (groovegrid): a questionnaire reached the maintainer with no plain summary above it as reply text ("Close app")
- [2026-12-04 01:37] (status) todo → done
- [2026-12-04 16:54] (comment) @kit-fix: (recurrence) groovegrid, session 18e3a4af-f4f5-431b-8b99-b99b92b15075, questionnaire "Pad jumps", 56 words stored as narration (filed as KIT-T1749, closed as this recurrence)
- [2026-12-04 17:45] (recurrence) road-generator, session d7af9c62-bff4-4591-8fa8-ca4b9f7ebe20, questionnaire "Terraces", 60 words stored as narration
- [2026-12-04 20:42] (recurrence) road-generator, session d7af9c62-bff4-4591-8fa8-ca4b9f7ebe20, questionnaire "Ruling text / Order", 49 words stored as narration
- [2026-12-04 20:43] (recurrence) groovegrid, session 18e3a4af-f4f5-431b-8b99-b99b92b15075, questionnaire "Recurrences", 40 words stored as narration
- [2026-12-04 20:46] (comment) @kit-fix: KIT-D183: a narration-only recurrence line no longer records a filing, so the process-failure-dispatch Stop gate asks for no fix agent for it; every other failure still does.
