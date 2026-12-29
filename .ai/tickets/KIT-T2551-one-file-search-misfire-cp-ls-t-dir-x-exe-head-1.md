---
id: KIT-T2551
title: one-file-search misfire: `cp $(ls -t dir/x-*.exe | head -1) $B/lib.exe` refused as a line-range read of lib.exe; head filters ls output…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T08:23:10Z
updated: 2026-12-29T08:23:10Z
---

## Description
one-file-search misfire: `cp $(ls -t dir/x-*.exe | head -1) $B/lib.exe` refused as a line-range read of lib.exe; head filters ls output inside a command substitution, the path after the closing paren is cp's target. Root cause: the splitter does not end the head segment at the closing paren of $().

kit-bug-shape: cap:bug:one-file-search-misfire-cp-ls-t-dir-x-exe-head-1:ae1cae3f
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed (2026-12-29, a9d4a458): a segment is judged up to the paren that closes a substitution it did not open, in the Rust gate and the JavaScript one, so head, tail, cut or sort on a pipe inside a substitution reads no file. Tests: hook-query-gate read_note 6, parity 1, query-gate-replacement exit 0. Live after the next publish.

## History
- [2026-12-29 08:23] (created) bug — one-file-search misfire: `cp $(ls -t dir/x-*.exe | head -1) $B/lib.exe` refused as a line-range read of lib.exe; head filters ls output…
- [2026-12-29 08:33] (landed) a9d4a458 A reader inside a substitution reads its pipe, not the path past the closing paren (implements KIT-T2551)
