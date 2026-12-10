---
id: KIT-T1888
title: Chris 2026-12-10 (RDG-D275): 'Your last message before going idle needs to be more concise and human readable.
type: feature
status: todo
priority: medium
milestone:
labels: [kit-feature]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-10T15:32:50Z
updated: 2026-12-10T15:32:50Z
---

## Description
Chris 2026-12-10 (RDG-D275): 'Your last message before going idle needs to be more concise and human readable. It's always a fucking useless nonsequitur to me.' 'That needs to be a KIT enforced rule.' Build a Stop gate on the closing reply (the message with no tool call): refuse a reply over a measured word ceiling (calibrate on past replies in the transcripts, propose the number with data), refuse markdown headings and more than a few bullets, require the first line to answer what he last asked, allow commit hashes only in one landed line, exempt a reply he asked to expand; print the shortening to do. Add the rule to the standing-rules block.

kit-bug-shape: cap:feature:chris-2026-12-10-rdg-d275-your-last-message-befo:cd140a4a
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Closing-reply ceiling census (652 past closing replies, median 242 words, 11 lines; defaults 120 words, 8 lines, 5 bullets set from the ruling's 'a few lines'; 546 of 652 would have been held): full numbers in KIT-N011.

## History
- [2026-12-10 15:32] (created) feature — Chris 2026-12-10 (RDG-D275): 'Your last message before going idle needs to be more concise and human readable.
- [2026-12-10 16:00] (landed) a6d4b5d4 hooks: closing-reply, idle-stop and quiet-hours gates; three standing rules (implements KIT-T1888, KIT-T1889)
