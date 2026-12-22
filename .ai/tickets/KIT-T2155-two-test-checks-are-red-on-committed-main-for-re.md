---
id: KIT-T2155
title: two test checks are red on committed main for reasons other than the model alias move: scripts/model-refresh.test.mjs 'orient prints the…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-22T16:45:46Z
updated: 2026-12-22T17:04:59Z
---

## Description
two test checks are red on committed main for reasons other than the model alias move: scripts/model-refresh.test.mjs 'orient prints the plain models line when fresh' wants a line starting 'models:' but orient prints '--- models:' since f51ed635 (KIT-T2058); hooks/question-brief-turn.test.mjs fails 'the real status report, which never used the old labels, passes' and 'the labelled brief still passes' on a git archive export of HEAD, cause not traced

kit-bug-shape: cap:bug:two-test-checks-are-red-on-committed-main-for-re:bd0e3e54
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
model-refresh.test.mjs now takes the expected "newest known" version from the opus alias; the line really reports the newest id in the lineup, and the two only coincide in the fixture kit.

Causes: the fresh models line got its "--- " block header in f51ed635 (KIT-T2058) so an over-budget start stops cutting it; only tests read the line, so the header stays and the check moved. The question checks went red in eb0d80d8, which enforces KIT-D204 (a questionnaire message holds only the decision): the real briefs they used as passing controls carry a receipt line and a status line, and one resend control carried a block-triage line. The audit is right; the controls now use the decision lines only, and one check asserts the full report is refused. Also red from the same commit: question-brief-narration (3) and question-brief-blocked (1), not listed when this was filed.

## History
- [2026-12-22 16:45] (created) bug — two test checks are red on committed main for reasons other than the model alias move: scripts/model-refresh.test.mjs 'orient prints the…
- [2026-12-22 17:04] (status) todo → review
