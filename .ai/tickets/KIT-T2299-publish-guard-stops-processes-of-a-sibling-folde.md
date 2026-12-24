---
id: KIT-T2299
title: publish guard stops processes of a sibling folder: stopProcessesUnder (scripts/runtime-publish-guard.mjs) matches the folder as plain…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T19:58:08Z
updated: 2026-12-24T19:58:08Z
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

## History
- [2026-12-24 19:58] (created) bug — publish guard stops processes of a sibling folder: stopProcessesUnder (scripts/runtime-publish-guard.mjs) matches the folder as plain…
