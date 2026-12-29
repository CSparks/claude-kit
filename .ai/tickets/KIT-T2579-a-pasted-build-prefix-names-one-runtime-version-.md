---
id: KIT-T2579
title: A pasted build prefix names one runtime version folder, so writers miss a published runner fix (2026-12-29, KIT-T2577 live for nobody who…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T17:31:02Z
updated: 2026-12-29T17:57:51Z
---

## Description
A pasted build prefix names one runtime version folder, so writers miss a published runner fix (2026-12-29, KIT-T2577 live for nobody who kept the old prefix). Printed prefixes name claude-kit-runtime/current instead.

kit-bug-shape: cap:bug:a-pasted-build-prefix-names-one-runtime-version-:80b50b97
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Rust printers (hook-orient, build-wrap, subagent guide, write-hold) name claude-kit-runtime/current (790cbd31, published); shim_path 5, port 3, subagent guide 9 passed. The .mjs printers still name their own folder. Build log: each build records one version folder and builds after each publish took the new one, one build of 790cbd31 ran across the 991ff888 publish. No printed line seen live yet.

## History
- [2026-12-29 17:31] (created) bug — A pasted build prefix names one runtime version folder, so writers miss a published runner fix (2026-12-29, KIT-T2577 live for nobody who…
- [2026-12-29 17:31] (landed) 790cbd31 Name the build shims through the runtime's current link (implements KIT-T2579)
- [2026-12-29 17:57] (status) todo → review
