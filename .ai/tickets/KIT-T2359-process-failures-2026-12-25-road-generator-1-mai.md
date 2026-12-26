---
id: KIT-T2359
title: process failures 2026-12-25 road-generator: (1) main thread piped a tracked .rhai script through head, refused by one-file-search; (2)…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T01:20:12Z
updated: 2026-12-26T05:00:30Z
---

## Description
process failures 2026-12-25 road-generator: (1) main thread piped a tracked .rhai script through head, refused by one-file-search; (2) main thread chained builds --wait --help with reads, refused by build-wrap; (3) church writer committed without naming paths in the shared index, then without regenerating the crate map

kit-bug-shape: cap:bug:process-failures-2026-12-25-road-generator-1-mai:3e0d5267
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
(2) fixed in eaf63600: builds --help / -h asks for no build prefix. (1) was a correct refusal of a shell read and needs no code. (3) a commit without named paths in the shared index is what the commit check's commit-foreign refusal is for; no code here.

## History
- [2026-12-26 01:20] (created) bug — process failures 2026-12-25 road-generator: (1) main thread piped a tracked .rhai script through head, refused by one-file-search; (2)…
- [2026-12-26 04:58] (landed) eaf63600 Help on builds needs no build prefix; a refused script help call names the Read tool (implements KIT-T2359, KIT-T2377)
- [2026-12-26 05:00] (status) todo → review
