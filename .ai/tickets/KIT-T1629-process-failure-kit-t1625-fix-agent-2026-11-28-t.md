---
id: KIT-T1629
title: process failure (KIT-T1625 fix agent, 2026-11-28): the agent chained sed -n 1,30p <file> | grep in one Bash call to read a file's imports; t
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-11-28T19:06:27Z
updated: 2026-11-28T19:06:27Z
---

## Description
process failure (KIT-T1625 fix agent, 2026-11-28): the agent chained sed -n 1,30p <file> | grep in one Bash call to read a file's imports; the one-file-search gate blocked it correctly. Root cause: a habit of reading a file range in a shell pipeline when Read/Grep was the tool; prevention: the agent brief's discipline block already names Read/Grep, so the gate is the prevention and held

kit-bug-shape: cap:bug:process-failure-kit-t1625-fix-agent-2026-11-28-t:ddb2ce70
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-11-28 19:06] (created) bug — process failure (KIT-T1625 fix agent, 2026-11-28): the agent chained sed -n 1,30p <file> | grep in one Bash call to read a file's imports; t
