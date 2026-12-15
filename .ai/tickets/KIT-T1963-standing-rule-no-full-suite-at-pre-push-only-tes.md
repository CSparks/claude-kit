---
id: KIT-T1963
title: Standing rule: no full suite at pre-push, only tests covering the changes; full suite runs once a day on a quiet machine
type: feature
status: todo
priority: medium
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-15T19:41:08Z
updated: 2026-12-15T19:41:08Z
---

## Description
Chris 2026-12-15 (stiletto decision ST-D258): 'We need to be compartmentalizing. There should be no full test before pre-push. There should just be test coverage for the changes that can run independently.' / 'Full suite tests should be intermittently. Ideally once per day on a quiet machine.' Work: add the line to the standing-rules block (hooks/lib/rule-block.mjs + agents via its test), correct any kit text or auto-pin/broker push path that orders a full suite before a push, and wire a daily quiet-machine full-suite run for rapid-game (reuse an existing scheduled-run mechanism; a red run files a ticket). The rapid-game gate script itself is ST-T962, done elsewhere.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T680, KIT-T354

Landed: rule line in rule-block + agents, contract source, gate texts, daily run scripts/daily-suite.mjs on the existing build-sweep task. Targeted runs: daily-suite.test.mjs 6 passed, build-sweep.test.mjs 55 passed, contract-rules.test.mjs 63 passed, gate-protocol.test.mjs 68 passed, dispatch-tests.test.mjs exit 0, suite-approval.test.mjs 4 passed, rule-block.test.mjs 36 passed on an export of the staged tree (red in the working tree only because of an earlier uncommitted KIT-D181 rewording of the search rule in rule-block.mjs and its test, left uncommitted).

## History
- [2026-12-15 19:41] (created) feature — Standing rule: no full suite at pre-push, only tests covering the changes; full suite runs once a day on a quiet machine
