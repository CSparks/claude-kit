---
id: KIT-T2753
title: builds --cancel leaves the kit-build --shim process and its git hash-object child alive: after cancelling run-20270102064337-wjiz its shim…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2027-01-02T06:58:56Z
updated: 2027-01-02T06:58:56Z
---

## Description
builds --cancel leaves the kit-build --shim process and its git hash-object child alive: after cancelling run-20270102064337-wjiz its shim kept 5 cores and the folder lock for 7 more minutes (edits refused by checkout-holder, the next run waited on it). Cancel should end the whole process tree. Related: KIT-T2752.

kit-bug-shape: cap:bug:builds-cancel-leaves-the-kit-build-shim-process-:8c2aacd2
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Same fault as KIT-T2748, fixed by 98b86b5c (the run is held in a Windows job that nothing leaves), published with 8ac5810b. Not re-run here against the hash-object child.

## History
- [2027-01-02 06:58] (created) bug — builds --cancel leaves the kit-build --shim process and its git hash-object child alive: after cancelling run-20270102064337-wjiz its shim…
