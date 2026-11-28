---
id: KIT-T1625
title: q missed callers: a town-plan subagent's q search for callers of a changed rg-townplan function did not return two callers inside the same c
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-11-28T18:52:16Z
updated: 2026-11-28T19:06:40Z
---

## Description
q missed callers: a town-plan subagent's q search for callers of a changed rg-townplan function did not return two callers inside the same crate (src/rounding.rs and src/trailer/lay.rs), found only when the build failed (2026-11-28, commit 8a4ad628)

kit-bug-shape: cap:bug:q-missed-callers-a-town-plan-subagent-s-q-search:ecec1a24
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-11-28 18:52] (created) bug — q missed callers: a town-plan subagent's q search for callers of a changed rg-townplan function did not return two callers inside the same c
- [2026-11-28 19:06] (comment) @claude: Cause: the town-plan agent's caller searches were q code ... | head (transcript agent-afdca3297d6a414da, 17:05). q match (full comment #1 in ## Notes)
### comment #1 [2026-11-28 19:06] @claude
Cause: the town-plan agent's caller searches were q code ... | head (transcript agent-afdca3297d6a414da, 17:05). q matched both files; scripts/code-index-query.mjs:274 ordered files by hit count then name, so (1) for 'ring::' files whose only hits sit inside a longer identifier (String::new, Ordering::) ranked level with or above trailer/lay.rs's use crate::ring::{ring, Strip}; (2) for 'LEAST_SIDE_M|least_plot|LEAST_DEPTH' the defining file's 8 hits filled head's 10 lines and rounding.rs (row 12) fell below the cut; the only size notice was the last row. Not staleness, not a path filter. Fix: scripts/q-code-rank.mjs ranks files with a whole-identifier hit first, and an answer over several files longer than ten lines opens with a row naming its totals and files. Test: scripts/code-index.test.mjs 'a caller search piped through head sees every file'.
- [2026-11-28 19:06] (status) todo → review
