---
id: KIT-T1635
title: q gap: unknown query 'x'
type: bug
status: done
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-11-28T20:36:13Z
updated: 2026-11-28T20:36:48Z
---

## Description
q x

kit-bug-shape: q-gap:verb:x
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
False filing: the first run of scripts/bin-runtime.test.mjs (KIT-T1633) reached the real bin/q through PowerShell's PATH before the stub kit held a q shim, and called it with the argument 'x'. Not a q gap. The test now gives every launch an isolated CLAUDE_KIT_REGISTRY and never launches a name the stub kit lacks.

## History
- [2026-11-28 20:36] (created) bug — q gap: unknown query 'x'
- [2026-11-28 20:36] (comment) seen again in claude-kit: q x
- [2026-11-28 20:36] (status) todo → done
