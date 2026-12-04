---
id: KIT-T1755
title: q show marks a decision wholly SUPERSEDED when a later decision supersedes one clause: GG-D128 supersedes only clause 1 of GG-D105 (free-tex
type: bug
status: done
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-04T22:21:17Z
updated: 2026-12-04T22:25:46Z
fixed_commit: f9597c34
---

## Description
q show marks a decision wholly SUPERSEDED when a later decision supersedes one clause: GG-D128 supersedes only clause 1 of GG-D105 (free-text 'the ... clause of GG-D105' in its supersedes field, set by t revise --file after t decide --supersedes GG-D105), yet q show GG-D105 still prints SUPERSEDED BY GG-D128 though its role table and bass weights stand. t decide/t revise have no clause-level supersede form and --supersedes cannot be cleared or narrowed (t revise --supersedes '' says nothing to change). Root cause: supersede is id-level only. GG-D104 -> GG-D068 uses the same free-text clause form and GG-D068 shows no banner, so the banner logic is inconsistent.

kit-bug-shape: cap:bug:q-show-marks-a-decision-wholly-superseded-when-a:83cda2be
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in f9597c34: amends: front matter (t decide/t revise --amends KEY-D####N), q show prints AMENDED (clause N) BY, t revise --drop-supersedes clears or narrows supersedes. GrooveGrid GG-D128 now amends GG-D105#1 only; q show GG-D105 prints AMENDED (clause 1) BY GG-D128. Root cause of the odd banner: the supersedes text "...GG-D105 (clause 1); the rest of GG-D105 stands" matched twice, and the second match (no parenthesis) retired the whole decision.

## History
- [2026-12-04 22:21] (created) bug — q show marks a decision wholly SUPERSEDED when a later decision supersedes one clause: GG-D128 supersedes only clause 1 of GG-D105 (free-tex
- [2026-12-04 22:25] (status) todo → done
