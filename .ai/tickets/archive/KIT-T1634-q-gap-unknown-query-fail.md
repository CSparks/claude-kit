---
id: KIT-T1634
title: q gap: unknown query 'fail'
type: bug
status: done
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-11-28T20:36:11Z
updated: 2026-11-28T20:44:15Z
---

## Description
q fail

kit-bug-shape: q-gap:verb:fail
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
False filing: the first run of scripts/bin-runtime.test.mjs (KIT-T1633) reached the real bin/q through PowerShell's PATH before the stub kit held a q shim, and called it with the argument 'fail'. Not a q gap. The test now gives every launch an isolated CLAUDE_KIT_REGISTRY and never launches a name the stub kit lacks.

## History
- [2026-11-28 20:36] (created) bug — q gap: unknown query 'fail'
- [2026-11-28 20:44] (status) todo → done
