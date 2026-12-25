---
id: KIT-T2343
title: one-file-search refuses a grep of a file in a temp folder when the command first does cd to that folder and names the file relatively (cd…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-25T21:27:54Z
updated: 2026-12-25T23:03:24Z
---

## Description
one-file-search refuses a grep of a file in a temp folder when the command first does cd to that folder and names the file relatively (cd C:/Users/<user>/AppData/Local/Temp/biz; grep -oE pattern n50.md): the gate resolves the relative name against the repo, not the cd target, though its own text allows any path outside every registered codebase. Root cause: segment paths are resolved without the preceding cd.

kit-bug-shape: cap:bug:one-file-search-refuses-a-grep-of-a-file-in-a-te:6433b818
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: the measured command had pipes after the cd (cd <temp>; grep ... n50.md | sort -u | head), and any pipe made the cd uncertain. A pipe no cd stands in no longer does. Test: kit-shell hardening_share1 a_pipe_away_from_the_cd_leaves_the_folder_it_chose (red first); compare_share1 and hook-query-gate pass.

## History
- [2026-12-25 21:27] (created) bug — one-file-search refuses a grep of a file in a temp folder when the command first does cd to that folder and names the file relatively (cd…
- [2026-12-25 23:03] (status) todo → review
