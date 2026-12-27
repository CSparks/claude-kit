---
id: KIT-T2457
title: Standing rules block: an agent never changes a project's established look on its own; a change to it is asked first
type: feature
status: doing
priority: medium
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T19:22:54Z
updated: 2026-12-27T20:14:06Z
---

## Description
Chris 2026-12-27, verbatim: '_NEVER_ FUCKING EVER take liberties on shit like that.' An agent replaced MarbleQuest's quantized grid-snapped overworld with smooth ground and curved roads. Add the rule to hooks/lib/rule-block.mjs and the contract, and make a dispatch brief for a visible system name its fixed look.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2016

## State 2026-12-27: the dispatch check is built; the block line and the contract line are not in, each with its exact patch below

**Dispatch check `fixed-look` (e20bdea3).** A project lists, under `fixed_looks` in its .ai/config.yml, the files whose look a decision fixes. A writer's brief whose `[paths:]` touch one is refused until it names that decision. Only declared paths are compared, never the brief's words. A project that lists none, a read-only brief, a brief with no paths or `[paths: *]`, and a brief for other files are never asked.

Measured on the 51 writer briefs of MarbleQuest sessions of the last 21 days (48 declare paths; a resumed session repeats some rows): with the list below, one brief is asked, the overworld hills and roads brief that broke the look. It named no ruling. The tree, pinata, wall, room, enemy and music briefs are not asked. Limits: it does nothing until a project lists its files; a brief that fixes a fault in a listed file without changing its look is asked too, and naming the decision clears it; it cannot see a brief that declares no paths (3 of 51), nor an agent that departs from the look after reading it.

Entry for D:/dev/marblequest/.ai/config.yml (that store is not this repo's, so it is not written):

    fixed_looks:
      - MAR-D063: crates/marblequest/src/world/stream/worldgen.rs, crates/marblequest/src/world/stream/config.rs, crates/marblequest/src/world/stream/routes.rs, crates/marblequest/src/world/stream/ground.rs, crates/marblequest/src/world/stream/roads, crates/marblequest/src/world/overworld.rs, crates/marblequest/assets/worldgen.layers.json

Tests: hook-dispatch-guard --test parity the_fixed_look_check (10 cases, both runners) passed; hook-dispatch-rules --test parity 2 passed; gate-protocol.test.mjs 69, gate-digest 14, agent-skeleton 12 passed.

**Standing-rules block: NOT landed, it does not fit.** The block is 6391 of 6400 characters. The new line takes 130 with its newline, so 121 must be freed. New line, after "When he says a part works it is frozen":

    Never change a project's established look or vision on your own: stop, and the question goes to Chris before anything is built.

Proposed cuts, which bring the block to exactly 6400:
1. "Record a rule or decision he states that turn (...); a tooling or process rule joins this block that turn." loses "; a tooling or process rule joins this block that turn" (54). The line "Every process rule he dictates goes into the kit the same turn (block and contract)" already says it.
2. The game-run line ends "...or takes focus." and loses " on his desktop" (15).
3. The title reads "STANDING RULES (every session, every agent, every turn)" and loses "tooling and process; " (21).
4. "When he says a part works it is frozen: fix only the broken part." loses ", never improve the working one" (31). This is the one cut that drops words of a rule; the frozen part still says it.
Then add `/established look or vision/` to REQUIRED in hooks/rule-block.test.mjs and run scripts/sync-rule-block-agents.mjs. Shortening rules that Chris dictated needs a yes first.

**Contract: NOT landed, held.** user-config/CLAUDE.global.md and docs/contract-details.md carry another writer's uncommitted edits. Line to add under WORKING RULES, after the "Five more rules he stated" bullet:

    - **A project's established look is fixed (KIT-D237).** An agent never changes a game's look or vision on its own, even when a request seems to need it: it stops, and the question goes to Chris before anything is built. A brief for a visible system states that system's fixed look and the rulings behind it. His words: "_NEVER_ FUCKING EVER take liberties on shit like that."

## History
- [2026-12-27 19:22] (created) feature — Standing rules block: an agent never changes a project's established look on its own; a change to it is asked first
- [2026-12-27 20:14] (status) todo → doing
- [2026-12-27 20:39] (landed) c28fead3 Standing rules: an agent never changes a project's established look on its own (implements KIT-T2457, KIT-D237)
