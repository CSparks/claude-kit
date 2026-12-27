---
id: KIT-T2447
title: query-gate miss: a tree search inside a backtick substitution nested in a quoted substitution is not refused, for example echo with a…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T18:38:01Z
updated: 2026-12-27T20:13:25Z
---

## Description
query-gate miss: a tree search inside a backtick substitution nested in a quoted substitution is not refused, for example echo with a dollar-paren holding grep -rn over src whose own argument holds a backtick pair. Root cause: the search reader gives up on a line it cannot split at the inner backtick and passes it. Found by hand 2026-12-27 while testing nested quotes for KIT-T2435; present before that change.

kit-bug-shape: cap:bug:query-gate-miss-a-tree-search-inside-a-backtick-:17286101
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed in e17921f6: a backtick substitution is read as the dollar-paren it equals, nested ones included, so a tree search in one is refused by its own rule and a filter of a command's output passes. Tests: hook-query-gate nested_quotes unit 2 and file 2, outside_names, cd_paths and hook_parity 7, parity with the JavaScript twin 1 passed.

## History
- [2026-12-27 18:38] (created) bug — query-gate miss: a tree search inside a backtick substitution nested in a quoted substitution is not refused, for example echo with a…
- [2026-12-27 19:59] (landed) e17921f6 The search gate reads a backtick substitution as the $(...) it equals (implements KIT-T2447)
- [2026-12-27 20:13] (status) todo → review
