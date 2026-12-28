---
id: KIT-T2463
title: Merge queued builds: the first build of a target folder compiles the targets of every queued build of the same package, profile, features and project once, each writer keeps its own result
type: feature
status: review
priority: medium
milestone:
labels: []
links: [KIT-T2302]
files: []
supersedes:
superseded_by:
created: 2026-12-27T20:49:04Z
updated: 2026-12-27T21:38:57Z
---

## Description
Ordered by the coordinator from the target folder finding on KIT-T2302. Several writers in one game crate queue for one target folder and nearly every turn recompiles the same library. Prove first on a small crate that an example build reuses the merged output and that one broken target fails no other writer's build; stop and report if either fails.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2051

Landed in 598a9ba6 and live since the runtime of that commit (published 21:22Z by the other kit writer).

**What it does.** When a cargo build's turn comes, it first compiles the named `--test` and `--example` targets of up to 4 queued builds of the same package together with its own, in one `cargo build --keep-going` (a check: `cargo check --keep-going`), into `<target>/broker/merged-build.log`. Then it runs its own command unchanged. Each queued build still runs its own command in its turn, with its own output and exit code, and finds its target compiled.

**Merged only when** kind, folder, target folder, packages, features, profile, `--target`, manifest flags and the CARGO_/RUST environment are the same. Checks merge only with checks.

**Not merged:** `--lib` tests, programs (`--bin`, plain `cargo build`: dev-dependency features differ, so cargo compiles again anyway), wide selections, unknown flags, `+toolchain`, aliases, a manifest with `[profile.test]`, a build still waiting for an edit, a build started from an older runtime.

**Difference from the plan on record:** the plan named `cargo test --no-run`. It failed the proof: `cargo build --example` compiles again after it. `cargo build --keep-going` passed.

**The two proofs asked for, on a small crate with real cargo.** (1) `cargo build --example`, `run --example` and `test --test` reuse the merged output. (2) With one test that does not compile and one that fails, each writer got its own output and exit code: only the broken target's own command failed to compile. Rounds of six queued writers: 12 on the code before the last changes and 5 on the final code. All 5 final rounds were right. Of the 12, one had a queued build end with exit 1 (the fault now fixed as KIT-T2464) and one hit a half-saved edit of mine in the checkout the rounds ran from.

**Limits.** About half of marblequest's queue is `--lib` tests, which this does not help. The build whose turn it is takes longer by the linking of up to 4 more targets. An edit that lands between the merged compile and a queued build's turn makes that build compile again. No gain on the live queue is measured yet.

**Off switch.** `"merge": "off"` in `~/.claude/claude-kit-build-budget.json` (read at every build), or `CLAUDE_KIT_BUILD_MERGE=off` for one shell. `CLAUDE_KIT_BUILD_WIDTH=full` also ends it. A fault of the merged step is printed as `[build-merge] nothing was compiled for the queued builds: ...` and the build goes on alone.

First merge seen on the live queue: marblequest, 2026-12-27 22:09:43Z to 22:10:07Z. Three queued builds of the game were compiled in one call that took 24 s and ended without error (target/broker/merged-builds.json, merged-build.log).

Each of the three merged builds (architecture_review, overworld_review, treat_review) ended with exit 0 in its own run; the first took 1.88 s of its own after 1271 s in the queue. The three marblequest runs that failed at 22:10 to 22:11Z were --lib and rg-graphics test runs, which are not merged, and failed on their own tests.

## Queued `--lib` test runs: the proof fails, nothing built

Six `cargo test --lib <filter>` runs of one scratch crate in one real queue, one of them with a failing test (script kit-merge-proof-run/prove4.mjs, readout rust/target/merge-lib-proof.txt):

- One of the six compiled anything (0.87 s). The other five found the test program ready (0.03 to 0.10 s) and ran their own test: five exit 0, the failing one exit 101, each with its own output.
- So there is nothing to merge between library test runs: they all build one and the same program, and cargo reuses it as long as no source changed. When a source changed in between, the program must be built again whatever was merged.
- A library test beside queued test files or examples shares no compile with them either: it is a separate build of the library (`cargo test --test aim` compiled again after the six). One call for both, `cargo test --no-run`, compiles examples as test programs, another output, so each example is then built a second time (rust/target/merge-proof2.txt, D1 and D2).

What makes the library runs half of the queue is their number and the edits between them, not a compile they could share.

## Proof on a small crate, 2026-12-27 (scratch crate, one library, one program, two examples, two test files)

Scripts and crate: C:/Users/Chris Sparks/AppData/Local/Temp/kit-merge-proof-run/prove.mjs and prove2.mjs. Readouts: rust/target/merge-proof.txt and merge-proof2.txt. Read from cargo's own list of what it built and what it reused.

**The form recorded on KIT-T2302 fails.** After `cargo test --no-run --lib --test passes --example good --example other`, `cargo build --example good` builds the example again: `cargo test` compiles an example as a test program, a different output. `cargo test` also refuses `--keep-going` (its nearest flag is `--no-fail-fast`).

**`cargo build --keep-going` as the merged call.** After `cargo build --keep-going --lib --bins --test passes --example good`, these compile nothing: `cargo build --example good`, `cargo run --example good`, `cargo build`, `cargo build --bin`, `cargo run --bin`, `cargo test --test passes`. Not covered, a separate test-mode compile: `cargo test --lib` and `cargo test --example good`.

**Rules the build must keep**
1. The first build of a group runs the merged call, drops its exit code, sends its output to a file, then runs its own command unchanged. The other builds' shims change nothing.
2. While the merged call runs, the first build's hold names every target it compiles, so the write guard covers them.
3. What may merge is judged from fields of the ticket (subcommand, packages, features, profile, target, toolchain, alias expanded), never from its label, which is cut at 100 characters. An unknown flag, a wide selector or a missing field means no merge. A build still waiting for an edit is left out.
4. Checks merge only with checks. Never across packages, feature sets, profiles or projects. A program build and a test build merge only if it is proven that dev-dependency features do not change the shared library.
5. A group size cap, as a named constant: the first build pays the other builds' link time inside its caller's time limit.
6. The off switch sits in the budget config file, read at each merged call, so agents already running obey it; an environment variable too, for tests.

## History
- [2026-12-27 20:49] (created) feature — Merge queued builds: the first build of a target folder compiles the targets of every queued build of the same package, profile, features and project once, each writer keeps its own result
- [2026-12-27 21:18] (landed) 598a9ba6 Queued builds of one package compile their test files and examples in one call (implements KIT-T2463)
- [2026-12-27 21:38] (status) todo → review
- [2026-12-27 21:39] (landed) ffb70666 Tickets: merging of queued builds, the queue crash, the two red tests, and the wait that said free too early (implements
- [2026-12-27 22:21] (landed) b46e9c88 Tickets: slow-hook numbers, the first merged build on the live queue, and the claims-release misfire (implements KIT-T24
