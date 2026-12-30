---
id: KIT-T2621
title: removed-in-use misfires: a Write that turns a top-level fn into a local closure of the same name (let sign = |bit| ..) is refused as…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-30T10:04:39Z
updated: 2026-12-30T10:30:37Z
---

## Description
removed-in-use misfires: a Write that turns a top-level fn into a local closure of the same name (let sign = |bit| ..) is refused as 'takes away what the crate still names', though the name is bound locally at every use; the check ignores let bindings (rapid-game rg-physics tests/ball_energy.rs, KIT-T2547)

kit-bug-shape: cap:bug:removed-in-use-misfires-a-write-that-turns-a-top:c944ea2e
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
2026-12-30, commit 395e177b (hook-holder-beat/src/local_names.rs). removed-in-use reads scopes: a let, a parameter, a closure parameter, a loop variable, an if-let binding or an item declared in the block takes the name over there. Still refused: the value of 'let sign = sign(1)', a use before the binding, after its block, in a function inside it, through a path. Still counted as a use, so possibly refused wrongly: a binding of a match arm, a pattern with braces, a text whose brackets do not pair. Also fixed, met on 2026-12-30: crate::door::x of a module 'door' was taken for a use of the removed function 'door'. Tests: removal 13. In force from the next publish.

395e177b is in the published copy b8aa89af; 85cecb0b (patterns compiled once) follows with the next publish.

Match arms (guard and value) and patterns with braces in let, if let, for, parameters and closures are read (hook-holder-beat/src/local_names.rs); removal 13 passed, 4 new passing and 8 new refused cases. Not read: matches!, and what follows an arm without a comma after an if or match value: a use there stays a use.

## History
- [2026-12-30 10:04] (created) bug — removed-in-use misfires: a Write that turns a top-level fn into a local closure of the same name (let sign = |bit| ..) is refused as…
- [2026-12-30 10:30] (status) todo → review
