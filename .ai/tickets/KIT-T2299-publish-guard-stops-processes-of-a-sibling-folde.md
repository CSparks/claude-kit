---
id: KIT-T2299
title: publish guard stops processes of a sibling folder: stopProcessesUnder (scripts/runtime-publish-guard.mjs) matches the folder as plain…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T19:58:08Z
updated: 2026-12-24T21:36:08Z
---

## Description
publish guard stops processes of a sibling folder: stopProcessesUnder (scripts/runtime-publish-guard.mjs) matches the folder as plain text, so runtime/abc also stops a process of runtime/abc1; the folder is also pasted into the PowerShell script text (curly quotes end the string) and into the pkill -f pattern unescaped. Found in the review of the Rust port 1d7560e8 (KIT-T2283)

kit-bug-shape: cap:bug:publish-guard-stops-processes-of-a-sibling-folde:fb27a1a5
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in d97d6e06 (JavaScript) and 9b0fca10 (Rust twin). scripts/runtime-publish.test.mjs: 46 passed; kit-store questions:: tests: 13 passed. The Unix pkill branch has not run on a Unix host.

## History
- [2026-12-24 19:58] (created) bug — publish guard stops processes of a sibling folder: stopProcessesUnder (scripts/runtime-publish-guard.mjs) matches the folder as plain…
- [2026-12-24 20:06] (landed) d97d6e06 The publish guard stops only the processes of the folder itself, and passes no path into script text (implements KIT-T22
- [2026-12-24 20:29] (landed) 9b0fca10 Close the holes found in the review of the question and shell-record port (implements KIT-T2283, KIT-T2299)
- [2026-12-24 21:36] (status) todo → review
