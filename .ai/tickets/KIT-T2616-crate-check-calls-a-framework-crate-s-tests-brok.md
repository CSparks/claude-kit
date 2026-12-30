---
id: KIT-T2616
title: crate-check calls a framework crate's tests broken when they are checked from the game's root, where a submodule crate's dev-dependencies are missing
type: bug
status: review
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-30T08:40:36Z
updated: 2026-12-30T09:40:50Z
---

## Description
2026-12-30, marblequest, agent aa783ac827f36fef7: cargo check of rg-screens tests from D:/dev/marblequest failed because path dependencies outside the root workspace get no dev-dependencies; crate-check then listed rg-screens as broken for every writer. The same check from rapid-game/rust passed. Root cause to fix: a failed check of a crate's TESTS run from a workspace the crate is not a member of says nothing about the crate; judge it only from its own workspace, or record it per workspace.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T860, KIT-T2569, KIT-T2339

Fixed in 94f5a3af: a failure of tests, examples or benchmarks alone, in a crate whose own workspace is not the one the check ran in, marks nothing and is not told to anyone; a library that fails is marked from anywhere. The build recorder uses the same rule. Tests: hook-file-rules broken_crates 15 passed (3 new), hook-crate-check port and noted 9 passed, kit-build known_break 1 passed. Goes live with the next publish.

## History
- [2026-12-30 08:40] (created) bug — crate-check calls a framework crate's tests broken when they are checked from the game's root, where a submodule crate's dev-dependencies are missing
- [2026-12-30 09:12] (landed) 94f5a3af A crate's tests are judged only from its own workspace, so a framework crate checked from a game is not called broken (i
- [2026-12-30 09:40] (status) todo → review
