---
id: KIT-T2259
title: Orchestrator committed and pushed new surface finishes after running only the room tests; the finish loader test in the same crate as the…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T13:20:05Z
updated: 2026-12-24T13:32:24Z
---

## Description
Orchestrator committed and pushed new surface finishes after running only the room tests; the finish loader test in the same crate as the changed data was not run and main carried a panic for about an hour. Root cause: a commit that edits a data file read by include_str is not mapped to the tests of the crate that includes it. Prevention: map include_str and include_bytes targets to the including crate in the commit test check.

kit-bug-shape: cap:bug:orchestrator-committed-and-pushed-new-surface-fi:f801efec
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-24 13:20] (created) bug — Orchestrator committed and pushed new surface finishes after running only the room tests; the finish loader test in the same crate as the…
- [2026-12-24 13:27] (comment) @claude: Commit gate now maps a file embedded by include_str!, include_bytes! or include! to the embedding crate (hooks/lib/crate (full comment #1 in ## Notes)
### comment #1 [2026-12-24 13:27] @claude
Commit gate now maps a file embedded by include_str!, include_bytes! or include! to the embedding crate (hooks/lib/crate-embeds.mjs, composed by crate-coverage.mjs): refused until the message says [tested: <crate>] or [no-test: reason]. Tests: node hooks/crate-embeds.test.mjs 13 passed; node hooks/crate-coverage.test.mjs 19 passed. Not covered: rapid-game scripts/gate/compartments.mjs still calls such a data change 'compiled, no test is known to read it' on the push side.
- [2026-12-24 13:28] (landed) 1e193728 A committed file that Rust source embeds counts the embedding crate as touched and names its test (implements KIT-T2259)
- [2026-12-24 13:32] (status) todo → review
