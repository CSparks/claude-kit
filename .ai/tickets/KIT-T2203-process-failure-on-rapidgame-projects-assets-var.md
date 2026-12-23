---
id: KIT-T2203
title: process failure: on RapidGame projects assets vary outside their dials.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-23T18:49:50Z
updated: 2026-12-23T20:37:17Z
---

## Description
process failure: on RapidGame projects assets vary outside their dials. Root cause: nothing checked a mesh script for a size or layout that moves with the seed alone, so scripts shipped with hidden seed rolls and '0 = seeded' dials (38 of 118 in road-generator); the only check lives in that game's review tool, covers no framework recipe, and gates no commit.

kit-bug-shape: cap:bug:process-failure-on-rapidgame-projects-assets-var:87b7aeff
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-23 18:49] (created) bug — process failure: on RapidGame projects assets vary outside their dials.
- [2026-12-23 20:19] (landed) 5cd7b528 The dial rule loads in every session, and a mesh script that rolls a choice from the seed is warned (implements KIT-T220
- [2026-12-23 20:22] (comment) @claude: Published 5cd7b528: rule line in the block and agents, pre-write warning seed-choice (warn, not block). Census 2026-12-2 (full comment #1 in ## Notes)
### comment #1 [2026-12-23 20:22] @claude
Published 5cd7b528: rule line in the block and agents, pre-write warning seed-choice (warn, not block). Census 2026-12-23: game assets 138 scripts, 20 flagged (131 roll lines in 20, 35 seed-is-zero labels in 12); rapid-game/rust 106 scripts, 12 flagged (31 roll lines). At least 4 flagged game scripts are scatter only (hay_bale, round_hay_bale, produce, produce_stand). Not caught: seed % n picks, r.next() thresholds, r.range sizes, a generator passed into another function. The rule-block test cap rose 6000 to 6200. Left uncommitted, another session's: the Realism/12+ seeds rule rewording in rule-block, its test, 20 agents, plus CLAUDE.global.md and docs. hooks/zz-repro.test.mjs is an untracked old probe.
- [2026-12-23 20:37] (status) todo → review
