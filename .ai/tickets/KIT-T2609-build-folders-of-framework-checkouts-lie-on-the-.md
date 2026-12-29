---
id: KIT-T2609
title: Build folders of framework checkouts lie on the mechanical drive D: (rapid-game/rust/target of marblequest,…
type: feature
status: todo
priority: medium
milestone:
labels: [kit-feature]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T20:35:04Z
updated: 2026-12-29T20:35:04Z
---

## Description
Build folders of framework checkouts lie on the mechanical drive D: (rapid-game/rust/target of marblequest, D:/dev/rapid-game-refactor/target) while E: is the build drive. Measured 2026-12-29 14:29: D: 0 % idle, a link step with 3 s of processor time took minutes, a framework test build 19 minutes. Wanted: every build folder of a registered project goes to E: by link, stale incremental caches (unused over a day) are cleared before the cap is reached: marblequest held 116 GB of them, 56 variants of the one crate marblequest

kit-bug-shape: cap:feature:build-folders-of-framework-checkouts-lie-on-the-:7cf7cc96
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
a5008 14:43: rapid-game/rust/target/debug and /release of marblequest are junctions to E:\build\marblequest\rapid-game\{debug,release} (started fresh; old folders kept as debug-old-on-D, release-old-on-D, build output, deletable). Other folders there (rg-t446, rg-t448, clean-room, tmp, wasm32) left. Sizes before: debug 38.9 GB, rg-t448 14.7, clean-room 3.6; E: 124.1 GB free. Before times (D:, warm, loaded machine, builds --log): 'cargo test -p rg-save -p rg-ui -p rg-screens --lib --no-run' compiled 6 min 32 s; 'cargo test -p rg-graphics --lib' compiled 12 min 56 s. The first build on E: is cold, so compare a later warm one of the same commands. Sweep now clears compile caches unused over a day on a filling drive. OPEN: D:\dev\rapid-game-refactor (a build was running there).

Done: marblequest's framework debug and release folders and rapid-game-refactor/rust/target/debug are junctions to E:/build; old folders kept beside them as *-old-on-D, to remove after one framework build and one game build pass from E: (look first). Stale-cache rule published in 0e80b862. Open: refactor folder size not measured before linking; E: was 365.9 of 390 GB cap at session start, so watch it on the first cold build; where the scheduled sweep runs from not checked; before/after build times not compared (before: 6 min 32 s for rg-save/rg-ui/rg-screens test build, 12 min 56 s for rg-graphics).

## History
- [2026-12-29 20:35] (created) feature — Build folders of framework checkouts lie on the mechanical drive D: (rapid-game/rust/target of marblequest,…
