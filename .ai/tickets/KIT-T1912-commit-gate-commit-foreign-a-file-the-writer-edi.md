---
id: KIT-T1912
title: commit-gate commit-foreign: a file the writer edited with the Edit tool this run (rapid-game shader_kit_built_lights.wgsl, RDG-T190 writer…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-11T10:19:47Z
updated: 2026-12-23T21:48:24Z
---

## Description
commit-gate commit-foreign: a file the writer edited with the Edit tool this run (rapid-game shader_kit_built_lights.wgsl, RDG-T190 writer a47d5fadbde9fda9b) shows as staged by no recorded writer; and its suggested fix (git commit -- <path>) commits the working-tree copy, which would sweep another writer's unstaged hunks of a partly staged file into the commit

kit-bug-shape: cap:bug:commit-gate-commit-foreign-a-file-the-writer-edi:2b2a4ff7
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-11 10:19] (created) bug — commit-gate commit-foreign: a file the writer edited with the Edit tool this run (rapid-game shader_kit_built_lights.wgsl, RDG-T190 writer…
- [2026-12-23 21:29] (comment) @claude: Fix: [staged-patch: <patch>] on a bare commit lifts the claim checks only while the index holds exactly the patch's chan (full comment #1 in ## Notes)
### comment #1 [2026-12-23 21:29] @claude
Fix: [staged-patch: <patch>] on a bare commit lifts the claim checks only while the index holds exactly the patch's changes; every claim refusal prints the route. hooks/lib/commit-staged-patch.mjs, test hooks/commit-staged-patch.test.mjs 7 passed, commit-staged-unclaimed 13 passed.
- [2026-12-23 21:46] (landed) 7aaecbf9 A writer can commit its own hunks of a shared file, and the red pre-write assertion reads the right words (implements KI
- [2026-12-23 21:48] (status) todo → review
