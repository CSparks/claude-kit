---
id: KIT-T1626
title: q code crashes with 'wholeHitTester is not defined' (exit 1) on: q code "pad_levelling:" --lang rust (a pattern ending in a colon with --lan
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-11-28T19:04:38Z
updated: 2026-11-28T19:50:25Z
---

## Description
q code crashes with 'wholeHitTester is not defined' (exit 1) on: q code "pad_levelling:" --lang rust (a pattern ending in a colon with --lang rust); the same pattern without --lang works. Root cause not checked: an undefined helper on the --lang path for patterns ending in punctuation.

kit-bug-shape: cap:bug:q-code-crashes-with-wholehittester-is-not-define:0c3ddc3e
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-11-28 19:04] (created) bug — q code crashes with 'wholeHitTester is not defined' (exit 1) on: q code "pad_levelling:" --lang rust (a pattern ending in a colon with --lan
- [2026-11-28 19:50] (comment) @claude: Cause: not a --lang or colon path. aebfede9 was written as six Edits (19:04:10-19:04:16Z); the first added the wholeHitT (full comment #1 in ## Notes)
### comment #1 [2026-11-28 19:50] @claude
Cause: not a --lang or colon path. aebfede9 was written as six Edits (19:04:10-19:04:16Z); the first added the wholeHitTester call to code-index-query.mjs, the last added its import. bare q runs the live checkout (bin/q -> scripts/q.mjs), so a q call in that window threw 'wholeHitTester is not defined'. Does not reproduce at aebfede9 or 11844582 (exit 0, from D:/dev/road-generator). Regression test added: a colon-ended pattern under --lang rust through the ranking and header path. Root prevention filed separately (the shims run the live checkout).
- [2026-11-28 19:50] (status) todo → review
