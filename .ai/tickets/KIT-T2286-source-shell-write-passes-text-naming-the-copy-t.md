---
id: KIT-T2286
title: source-shell-write passes text naming the copy tool install on a source file when it is echoed into sh; seen in runtime 03840b2f, so older…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T18:35:50Z
updated: 2026-12-24T18:35:50Z
---

## Description
source-shell-write passes text naming the copy tool install on a source file when it is echoed into sh; seen in runtime 03840b2f, so older than KIT-T2265. The blind word check keeps the opening quote on the word, so it is not read as install and is blanked (hooks/lib/package-install.mjs blankArgumentInstall). The same shape with cp is refused.

kit-bug-shape: cap:bug:source-shell-write-passes-text-naming-the-copy-t:f59cdcca
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-24 18:35] (created) bug — source-shell-write passes text naming the copy tool install on a source file when it is echoed into sh; seen in runtime 03840b2f, so older…
