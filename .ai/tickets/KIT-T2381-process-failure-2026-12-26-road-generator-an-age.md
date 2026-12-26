---
id: KIT-T2381
title: process failure 2026-12-26 road-generator: an agent ran two crates' whole library suites (420 tests, 89 s) without approval because its…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T03:56:46Z
updated: 2026-12-26T04:38:40Z
---

## Description
process failure 2026-12-26 road-generator: an agent ran two crates' whole library suites (420 tests, 89 s) without approval because its cargo test filter was a bare underscore, which matches every test name. Prevention: the suite gate treats a filter that matches nearly every name (empty, _, a single letter) as a whole suite

kit-bug-shape: cap:bug:process-failure-2026-12-26-road-generator-an-age:d537f828
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Landed 6f144124. build-wrap refuses a cargo test whose filter is empty, _ or one character, foreground, background or through builds --run; the broker submit gate counts it as suite-shaped. No gate read a direct test command before this. A named test file (--test x) with such a filter passes. Still passing and not covered: cargo test -p x --lib with no filter (a whole library suite counted as targeted). Tests: hook-build-wrap tests/broad_filter.rs (3), port.rs (3), scripts/broker/landgate.test.mjs (7).

Second case: the fix agent ran all of hook-commit-gate's library tests and every one of its test files across several calls without approval. Several targeted-looking calls together made a whole crate suite; no gate counts calls together, and this is not covered by the filter refusal in 6f144124.

Third case, 2026-12-25 23:44 (process failure, road-generator paver agent a9d5ea8bc4266ff91): cargo test -p rg-townplan --lib ... -- --skip layout ran a crate's whole library suite with no approval. An unfiltered --lib, and one filtered only by --skip, still pass the check. Prevention wanted: count both as a suite when the command runs, as the empty and one-character filters are.

905836b6, not published yet: an unfiltered --lib and a run filtered only by --skip are refused and counted as suite commands; a command ending in an approval tag passes these two. A bare cargo test -p X with no --lib is still not refused at the command.

93c81bac: a bare cargo test -p X is refused at the command too; approval tag passes.

## History
- [2026-12-26 03:56] (created) bug — process failure 2026-12-26 road-generator: an agent ran two crates' whole library suites (420 tests, 89 s) without approval because its…
- [2026-12-26 04:38] (status) todo → review
- [2026-12-26 05:54] (landed) 905836b6 Library tests with no name and a skip-only filter are a whole suite (implements KIT-T2381)
- [2026-12-26 06:53] (landed) 93c81bac A cargo test that names no test is a whole suite at the command (implements KIT-T2381)
