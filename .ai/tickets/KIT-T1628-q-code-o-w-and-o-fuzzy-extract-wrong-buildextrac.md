---
id: KIT-T1628
title: q code -o -w and -o --fuzzy extract wrong: buildExtractor (scripts/code-index-query.mjs) writes `\b(?:...)\b` as `\b` inside a template lite
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-11-28T19:06:20Z
updated: 2026-11-28T19:06:20Z
---

## Description
q code -o -w and -o --fuzzy extract wrong: buildExtractor (scripts/code-index-query.mjs) writes `\b(?:...)\b` as `\b` inside a template literal (a backspace, so -o -w extracts nothing) and splits fuzzy terms on /s+/ instead of /\s+/ (found under KIT-T1625, not checked by a run)

kit-bug-shape: cap:bug:q-code-o-w-and-o-fuzzy-extract-wrong-buildextrac:b71ddd25
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-11-28 19:06] (created) bug — q code -o -w and -o --fuzzy extract wrong: buildExtractor (scripts/code-index-query.mjs) writes `\b(?:...)\b` as `\b` inside a template lite
