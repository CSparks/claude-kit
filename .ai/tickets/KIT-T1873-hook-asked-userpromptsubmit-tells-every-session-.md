---
id: KIT-T1873
title: Hook 'asked' (UserPromptSubmit) tells every session to open its reply with answers to Chris's questions that he has not seen, including…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-09T20:20:50Z
updated: 2026-12-17T19:03:33Z
---

## Description
Hook 'asked' (UserPromptSubmit) tells every session to open its reply with answers to Chris's questions that he has not seen, including answers to questions he put to a DIFFERENT agent (V100 and pits-compression answers surfaced in the road-generator session on 2026-12-09). Chris: 'You shouldn't be replying to questions I asked another agent directly.' Root cause to find: the hook selects unseen answers by user, not by the asking session. Fix: surface only answers to questions this session asked, scoped by session id or project; the answers page stays the place for the rest. Also: the hook made the session answer 'Why are you responding?' by writing an answer record, which doubled the noise.

kit-bug-shape: cap:bug:hook-asked-userpromptsubmit-tells-every-session-:99563e5d
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked 2026-12-17: f3193ccc landed the fix (an answer is announced only to the session that asked it; asked-capture, asked-store, asked-scope test). asked-scope passes 9/0 on main today. The later misfire filed as KIT-T2021 (another session's message recorded as his question) is a different cause, fixed in 08ec1681.

## History
- [2026-12-09 20:20] (created) bug — Hook 'asked' (UserPromptSubmit) tells every session to open its reply with answers to Chris's questions that he has not seen, including…
- [2026-12-17 19:03] (status) todo → review
