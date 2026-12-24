---
id: KIT-T2231
title: q code --path rust/audio/rg-music run from D:/dev/marblequest/rapid-game answered for D:/dev/road-generator/rapid-game (another checkout…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T04:56:30Z
updated: 2026-12-24T04:56:30Z
---

## Description
q code --path rust/audio/rg-music run from D:/dev/marblequest/rapid-game answered for D:/dev/road-generator/rapid-game (another checkout of the same framework) and found nothing: q resolves the repo to the wrong checkout. Seen on RG-T443.

kit-bug-shape: cap:bug:q-code-path-rust-audio-rg-music-run-from-d-dev-m:e4eef723
first seen in rapid-game. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Root cause: a framework submodule takes the registered framework's store (KIT-T738), and codeRoot turned that store back into the registered checkout, so q code, sym and file searched the other copy. Fix in scripts/code-root.mjs: when the store's checkout does not contain the cwd, the cwd's own git checkout answers. Store resolution for t, cap, q fts and q show is unchanged. Test: scripts/code-root.test.mjs, 3 cases failed before, 11 passed after. Reproduced from D:/dev/marblequest/rapid-game: a q code search with --path rust/audio/rg-music lists files there.

## History
- [2026-12-24 04:56] (created) bug — q code --path rust/audio/rg-music run from D:/dev/marblequest/rapid-game answered for D:/dev/road-generator/rapid-game (another checkout…
- [2026-12-24 07:28] (landed) 8b2539ef q searches the checkout it is run in when the store's checkout is another one (implements KIT-T2231)
