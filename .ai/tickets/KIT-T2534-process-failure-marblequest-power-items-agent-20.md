---
id: KIT-T2534
title: process failure (marblequest, power items agent, 2026-12-28 23:57): edited an example that needs compiling while the coordinator held a…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T05:58:08Z
updated: 2026-12-29T05:58:08Z
---

## Description
process failure (marblequest, power items agent, 2026-12-28 23:57): edited an example that needs compiling while the coordinator held a no-build pause, so the edit could not be checked before the turn ended. Undone. Root cause: the pause note forbids edits under src only, while crate-check wants a cargo check after any edit of the crate. Prevention wanted: a build pause the kit knows about, under which an edit of any compiled file (src, examples, tests) is refused with the reason, and crate-check says so instead of ordering a cargo check

kit-bug-shape: cap:bug:process-failure-marblequest-power-items-agent-20:1391ab12
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Answer, 2026-12-29: yes, a coordinator's pause can be a simple mark the edit hook reads, as the coordinator's own order. NOT BUILT: it is not small.
Shape: one file per paused package beside the file-holder records (who set it, why, when); set and lifted by `builds --pause <crate> "<why>"` and `builds --resume <crate>`; read in two places: the edit hook (hook-holder-beat: a file for which is_build_input holds, inside that package, src, examples and tests alike, is refused at once with the reason, no 240 s wait) and hook-crate-check, which names the pause in place of ordering cargo check.
Why not small: three programs change (the builds command, the edit hook, the crate check), a shell command that writes a source file needs the same reading, and a forgotten mark would shut a crate to every writer, so it needs a rule for when it lapses, with tests for each. It also adds a refusal of edits, which is worth weighing against edits landing freely.
Until then: a pause note names the whole crate folder (src, examples, tests, Cargo.toml), not src alone.

## History
- [2026-12-29 05:58] (created) bug — process failure (marblequest, power items agent, 2026-12-28 23:57): edited an example that needs compiling while the coordinator held a…
