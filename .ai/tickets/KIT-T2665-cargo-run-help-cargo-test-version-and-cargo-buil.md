---
id: KIT-T2665
title: cargo run -- --help, cargo test version and cargo build -p help skip the build queue and the drive check: kit-build/src/command.rs judge()…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T16:41:13Z
updated: 2026-12-31T16:51:17Z
---

## Description
cargo run -- --help, cargo test version and cargo build -p help skip the build queue and the drive check: kit-build/src/command.rs judge() looks for help and version words in every argument. Root cause: reproduced in audit note KIT-N015 on 2026-12-23 with its fix, never ticketed, and carried into the Rust port. Fix: help or version only as the subcommand, flags only ahead of a bare --, option values skipped

kit-bug-shape: cap:bug:cargo-run-help-cargo-test-version-and-cargo-buil:64bd9065
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-31 16:41] (created) bug — cargo run -- --help, cargo test version and cargo build -p help skip the build queue and the drive check: kit-build/src/command.rs judge()…
- [2026-12-31 16:51] (comment) @claude: Fixed in rust/crates/kit-build/src/command.rs; cargo test -p kit-build --lib command::tests 4 passed. install --version  (full comment #1 in ## Notes)
### comment #1 [2026-12-31 16:51] @claude
Fixed in rust/crates/kit-build/src/command.rs; cargo test -p kit-build --lib command::tests 4 passed. install --version <v> also counts as a build. scripts/broker/build-classify.mjs still has the fault (out of scope).
- [2026-12-31 16:51] (status) todo → review
