---
id: KIT-T2500
title: A decision's title or summary states as ruled what the maintainer's quoted words do not say
type: bug
status: review
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T02:13:40Z
updated: 2026-12-28T02:28:49Z
---

## Description
GrooveGrid GG-D213 was titled 'a shipped machine compiles to one loop' and GG-D214 'one program each'; his quoted words said neither, and the wording was later taken for his ruling. Root cause: t decide only checked that a quote exists where source: names him, and t revise checked nothing. Prevention: scripts/decision-support.mjs compares the title, summary and Decision with the quoted words.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] The original GG-D213 title is refused, and a title part, summary or Decision sentence sharing no subject word with his quotes is marked (scripts/decision-support.test.mjs).

## Plan
1.

## Notes
Not checkable: a claim that reuses one of his words and adds a new one, a negation turned round, a genuine quote, a record that quotes nobody. The stores hold older decisions the check would refuse by title (GrooveGrid 19 of 167 that quote him, kit 9 of 108, road-generator 36 of 236); they are not changed.

## History
- [2026-12-28 02:13] (created) bug — A decision's title or summary states as ruled what the maintainer's quoted words do not say
- [2026-12-28 02:14] (comment) criterion added: The original GG-D213 title is refused, and a title part, summary or Decision sentence sharing no subject word with his quotes is marked (scripts/decision-support.test.mjs).
- [2026-12-28 02:14] (comment) ticked: The original GG-D213 title is refused, and a title part, summary or Decision sentence sharing no subject word with his quotes is marked (scripts/decision-support.test.mjs).
- [2026-12-28 02:28] (status) todo → review
