---
id: KIT-T2066
title: source-shell-write refuses as ambiguous shell quoting a command with no escaped quotes: cd /d/dev/claude-kit && timeout 160 node…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-18T00:26:46Z
updated: 2026-12-18T00:26:46Z
---

## Description
source-shell-write refuses as ambiguous shell quoting a command with no escaped quotes: cd /d/dev/claude-kit && timeout 160 node target/t2015/slow-q.mjs 'C:/Users/Chris Sparks/.claude/projects/D--dev-pits-compression' 'q code.*--regex' 30000 > target/t2015/slow-qre.txt 2>&1 (the same command with only the double-quoted path argument passes); the block names 'code piped into an interpreter' at character 0 and the write word '>'

kit-bug-shape: cap:bug:source-shell-write-refuses-as-ambiguous-shell-qu:6251cc7e
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-18 00:26] (created) bug — source-shell-write refuses as ambiguous shell quoting a command with no escaped quotes: cd /d/dev/claude-kit && timeout 160 node…
