---
id: KIT-T2222
title: Process failure 2026-12-23: a session ran cargo clean -p marblequest twice in the shared marblequest checkout for a build timing while…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: [scripts/broker/clean-guard.mjs, scripts/broker/clean-guard.test.mjs, scripts/broker/build-run.mjs, scripts/broker/detached-run.mjs]
supersedes:
superseded_by:
created: 2026-12-23T23:44:33Z
updated: 2026-12-24T05:11:44Z
---

## Description
Process failure 2026-12-23: a session ran cargo clean -p marblequest twice in the shared marblequest checkout for a build timing while another live session was running tests from the same target folder, and deleted its built test programs (21875 files, 48.5 GiB, then 662 files). Root cause: the check before it looked only for running cargo or rustc processes, not for other live sessions using the checkout, and nothing in the kit guards cargo clean in a shared target folder. Prevention wanted: the build shim refuses cargo clean in a checkout where another live session or writer is active, names that session, and points to a private target folder for timings

kit-bug-shape: cap:bug:process-failure-2026-12-23-a-session-ran-cargo-c:8f2c22bd
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Built in 1ecdeb84, eadabeb9 and 75858aed. The build shim refuses cargo clean while another writer is recorded in the checkout, its superproject or submodules (holder, file claim, running builds --run) or holds build cores there; unreadable records refuse. Tests in clean-guard.test.mjs run against a fake cargo; no real clean. Not seen: toolchain cargo called by path or through rustup run, a shell delete of the target folder, a shell without the shim on PATH, a program started by cargo run or by hand once its writer has not edited for 15 minutes, and a shared target folder outside every tree named by CARGO_TARGET_DIR with no running build (a cargo config target-dir stays guarded by the checkout's writers).

## History
- [2026-12-23 23:44] (created) bug — Process failure 2026-12-23: a session ran cargo clean -p marblequest twice in the shared marblequest checkout for a build timing while…
- [2026-12-24 04:43] (landed) 1ecdeb84 The build shim refuses cargo clean while another live writer uses the folder (implements KIT-T2222)
- [2026-12-24 04:57] (landed) eadabeb9 The clean guard matches a hold with no target folder by its working folder, and loads for a clean alone (implements KIT-
- [2026-12-24 05:09] (landed) 75858aed The clean guard counts a builds --run still going as a user of the checkout (implements KIT-T2222)
- [2026-12-24 05:11] (files) set 4 paths, list now 4
- [2026-12-24 05:11] (status) todo → review
