---
id: KIT-T1890
title: source-shell-write misfire: cp agents/*.md target/t1888/tree/agents/ (a glob source copied INTO target/) was refused as a write to…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-10T15:57:16Z
updated: 2026-12-10T15:57:16Z
---

## Description
source-shell-write misfire: cp agents/*.md target/t1888/tree/agents/ (a glob source copied INTO target/) was refused as a write to agents/*.md/any.rs; the glob source is read as the destination. Sibling of KIT-T1685 (brace expansion), now for a * glob. Root cause: a glob operand's expansion is not resolved, so the cp destination is mis-identified. Seen by the kit agent building a HEAD-plus-mine test tree for KIT-T1888.

kit-bug-shape: cap:bug:source-shell-write-misfire-cp-agents-md-target-t:15b7d91c
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-10 15:57] (created) bug — source-shell-write misfire: cp agents/*.md target/t1888/tree/agents/ (a glob source copied INTO target/) was refused as a write to…
