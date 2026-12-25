---
id: KIT-T2309
title: q gap: 'code' has no -w=false flag
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-25T07:14:36Z
updated: 2026-12-25T08:21:02Z
---

## Description
q code StepPitch\b.*setProperty|setProperty\s*\(\s*id::StepPitch\b|StepPitch,  --regex --path src -w=false

kit-bug-shape: q-gap:flag:code:-w=false
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-25 07:14] (created) bug — q gap: 'code' has no -w=false flag
- [2026-12-25 08:07] (comment) seen again in claude-kit: q code -- StepPitch --path scripts/q-gap.mjs -w=false
- [2026-12-25 08:20] (comment) @claude: Fixed, commit abdcb043: a flag written with =value, or in grep's long spelling, is answered with the q form and files no (full comment #1 in ## Notes)
### comment #1 [2026-12-25 08:20] @claude
Fixed, commit abdcb043: a flag written with =value, or in grep's long spelling, is answered with the q form and files nothing; a flag q has no form of still files. Test: scripts/kit-bug.test.mjs. Live q answers this way only after the next publish.
- [2026-12-25 08:21] (status) todo → review
