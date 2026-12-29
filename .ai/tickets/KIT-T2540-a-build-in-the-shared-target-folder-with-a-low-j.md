---
id: KIT-T2540
title: A build in the shared target folder with a low -j (cargo test -j 3) held it over 6 minutes at 1 to 3 cores while 7 other builds waited;…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T07:09:36Z
updated: 2026-12-29T07:09:36Z
---

## Description
A build in the shared target folder with a low -j (cargo test -j 3) held it over 6 minutes at 1 to 3 cores while 7 other builds waited; the build shim should give a shared-folder build the free cores or warn when others wait (coordinator's own '3 threads' order caused it, 2026-12-29 01:01-01:08)

kit-bug-shape: cap:bug:a-build-in-the-shared-target-folder-with-a-low-j:41800330
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
2026-12-29: built. In the workspace's own target folder (no --target-dir and no CARGO_TARGET_DIR) a -j or --jobs is set aside, said in one line, and the build is sized and grown as if none were given; a folder of its own keeps -j. CARGO_BUILD_JOBS and a config jobs line still count. Only the Rust runner, not the Node one. Tests: kit-build wide 1, lib core_counts 1. Not published.

## History
- [2026-12-29 07:09] (created) bug — A build in the shared target folder with a low -j (cargo test -j 3) held it over 6 minutes at 1 to 3 cores while 7 other builds waited;…
- [2026-12-29 07:11] (landed) fc6561ce A build in the folder others queue for is not held to a low -j; one with a target folder of its own keeps it (implements
