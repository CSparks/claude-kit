---
id: KIT-T2354
title: source-shell-write refused a commit of crates/rdg-world/src/hygiene.rs (road-generator, RDG-T228, 2026-12-25) saying it changed since a…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T00:08:33Z
updated: 2026-12-26T02:53:51Z
---

## Description
source-shell-write refused a commit of crates/rdg-world/src/hygiene.rs (road-generator, RDG-T228, 2026-12-25) saying it changed since a shell call the hand-write check could not finish; the file had only been changed by Edit. Re-saving it unchanged through Write cleared it. Root cause not checked: an unfinished hand-write check appears to be treated as a shell write even when an Edit is on record

kit-bug-shape: cap:bug:source-shell-write-refused-a-commit-of-crates-rd:40384cba
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed with KIT-T2365 (8d6df32e). Tests: kit-store hand_writes (9 pass).

## History
- [2026-12-26 00:08] (created) bug — source-shell-write refused a commit of crates/rdg-world/src/hygiene.rs (road-generator, RDG-T228, 2026-12-25) saying it changed since a…
- [2026-12-26 01:53] (landed) 8d6df32e A shell call that could not be compared finds nothing by itself (implements KIT-T2365, KIT-T2354, KIT-T2363)
- [2026-12-26 02:53] (status) todo → review
