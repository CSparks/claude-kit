---
id: KIT-T1927
title: pre-send warn-only nudge for prose-ask phrases: no hook runs before an assistant text is written (Stop fires after the closing reply,…
type: feature
status: todo
priority: medium
milestone:
labels: [kit-feature]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-14T20:01:12Z
updated: 2026-12-14T20:01:12Z
---

## Description
pre-send warn-only nudge for prose-ask phrases: no hook runs before an assistant text is written (Stop fires after the closing reply, PreToolUse sees tool input only), so the only pre-send check is the voluntary q gates reply --draft dry run; build a warning-only PostToolUse nudge that reads the newest assistant text block from the transcript and, when it carries waiting for/on your, awaiting your, your sign-off, tell me, let me know or report back to me, prints the safe rewording (name the state or the acting agent, drop the address); never blocks, never changes HARD_PHRASES or exemptions. Follow-on to KIT-T1887, KIT-T1926, KIT-D194

kit-bug-shape: cap:feature:pre-send-warn-only-nudge-for-prose-ask-phrases-n:a3499391
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
The description's premise that no hook runs before assistant text is shown is out of date: Claude Code has a MessageDisplay event, display only, which can replace the text on screen (details and the open choice on KIT-T2512).

## History
- [2026-12-14 20:01] (created) feature — pre-send warn-only nudge for prose-ask phrases: no hook runs before an assistant text is written (Stop fires after the closing reply,…
