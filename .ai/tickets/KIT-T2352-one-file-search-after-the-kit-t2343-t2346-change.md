---
id: KIT-T2352
title: one-file-search after the KIT-T2343/T2346 change: two fail-open cases found by the automatic security review: a pipe continued across a…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-25T23:05:42Z
updated: 2026-12-25T23:41:33Z
---

## Description
one-file-search after the KIT-T2343/T2346 change: two fail-open cases found by the automatic security review: a pipe continued across a newline is read as a plain line (kit-shell/src/shell_cwd.rs), and a variable that is rebound later or assigned conditionally is trusted for the outside-repo exemption (kit-shell/src/judges/search_outside.rs). Dispatched to the same kit agent on 2026-12-25

kit-bug-shape: cap:bug:one-file-search-after-the-kit-t2343-t2346-change:65fdf849
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Both cases fixed, never published. Tests: kit-shell hardening_share1 (a_pipe_away_from_the_cd_leaves_the_folder_it_chose, a_value_that_may_not_be_the_literal_is_left_unexpanded_for_a_read), hook-query-gate tests/cd_paths.rs.

## History
- [2026-12-25 23:05] (created) bug — one-file-search after the KIT-T2343/T2346 change: two fail-open cases found by the automatic security review: a pipe continued across a…
- [2026-12-25 23:41] (status) todo → review
