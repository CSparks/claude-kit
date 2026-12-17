---
id: KIT-T2021
title: asked hook: a message from another Claude session (cross-session-message) that contains a question is recorded on Chris's question page as…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T18:05:07Z
updated: 2026-12-17T18:22:30Z
---

## Description
asked hook: a message from another Claude session (cross-session-message) that contains a question is recorded on Chris's question page as his own question, word for word, and the session is told to answer it to him; seen 2026-12-17 in a pits-compression session, dismissed by hand. Agent hand-backs and system notices may be read the same way: not checked

kit-bug-shape: cap:bug:asked-hook-a-message-from-another-claude-session:f6e375b6
first seen in pits-compression. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: the prompt path. A message from another session reaches the hook as the prompt text itself, wrapped in a cross-session-message tag; the filter knew only a leading agent-message tag, and judged a message by its first characters, so a block after his words (or his words after a block) was judged whole. In transcripts these messages are queued entries of origin peer or meta entries, already skipped (census of two weeks: 24 queued peer, 69 meta; 622 of his messages, 171 question sentences, unchanged by the fix). Fix in the scanner: blocks wrapped by the harness (cross-session-message, agent-message, teammate-message, channel, task-notification, system-reminder, local-command output, user-prompt-submit-hook) that open at a line start are cut, the rest judged as his words; a user entry whose origin kind is not human is skipped. Scheduled prompts: none in two weeks of transcripts, form not checked; an origin other than human is skipped. Not the same cause as KIT-T1873, which was answers announced to the wrong session (fixed by session scope in f3193ccc; that ticket still reads todo).

## History
- [2026-12-17 18:05] (created) bug — asked hook: a message from another Claude session (cross-session-message) that contains a question is recorded on Chris's question page as…
- [2026-12-17 18:14] (status) todo → doing
- [2026-12-17 18:22] (status) doing → review
