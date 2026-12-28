---
id: KIT-T2519
title: A muddled questionnaire answer was built as default-on sound behaviour and pinned sounds were re-recorded: Chris answered 26 Dec 'Neither…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: [hooks/lib/answer-rejections.json, hooks/lib/answer-rejections.mjs, scripts/decision-rejected-answer.mjs, scripts/t-decide.mjs, rust/crates/hook-question-brief-audit/src/rejected.rs]
supersedes:
superseded_by:
created: 2026-12-28T22:25:43Z
updated: 2026-12-28T22:37:17Z
---

## Description
A muddled questionnaire answer was built as default-on sound behaviour and pinned sounds were re-recorded: Chris answered 26 Dec 'Neither description here makes any fucking sense. Use it right fuckign now wherever it makes fucking sense' (GG-D187); the question was not re-asked, the recorded decision read it as 'switched on, no off switch, no old sound', players joined and slid notes by default, and games' playback broke. Root cause: an answer that rejects the question is accepted as a ruling, and re-recording pinned output needs no quoted approval of the audible change.

kit-bug-shape: cap:bug:a-muddled-questionnaire-answer-was-built-as-defa:9b01c5b6
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] t decide refuses a decision that quotes an answer rejecting its question, unless the answer to the re-asked question or what stays open is in the draft (scripts/decision-rejected-answer.test.mjs)
- [x] The hook after a questionnaire names such an answer as no ruling and says to ask again (rust/crates/hook-question-brief-audit/tests/rejected_answer.rs)

## Plan
1.

## Notes
Tests: scripts/decision-rejected-answer.test.mjs 5 passed, scripts/t-decide.test.mjs 14 passed, cargo test -p hook-question-brief-audit 6 passed. Replay: 8 of 620 real questionnaire answers match, all of them rejecting; 3 of 2143 recorded decisions quote one (GG-D123, GG-D187, RDG-D206). Limits: a draft that leaves the rejecting words out passes t decide, so the hook's note right after the answer covers that case; the hook reads tool_response.answers, whose shape was taken from the transcript's toolUseResult, not from a captured live event. The pinned re-record approval is KIT-T2520, not built.

t revise --file and t edit --section Body carry the same check: decision-rejected-answer 7 passed, t-edit 16, decision-support 7 passed.

## History
- [2026-12-28 22:25] (created) bug — A muddled questionnaire answer was built as default-on sound behaviour and pinned sounds were re-recorded: Chris answered 26 Dec 'Neither…
- [2026-12-28 22:34] (comment) criterion added: t decide refuses a decision that quotes an answer rejecting its question, unless the answer to the re-asked question or what stays open is in the draft (scripts/decision-rejected-answer.test.mjs)
- [2026-12-28 22:34] (comment) criterion added: The hook after a questionnaire names such an answer as no ruling and says to ask again (rust/crates/hook-question-brief-audit/tests/rejected_answer.rs)
- [2026-12-28 22:34] (comment) ticked: t decide refuses a decision that quotes an answer rejecting its question, unless the answer to the re-asked question or what stays open is in the draft (scripts/decision-rejected-answer.test.mjs)
- [2026-12-28 22:35] (comment) ticked: The hook after a questionnaire names such an answer as no ruling and says to ask again (rust/crates/hook-question-brief-audit/tests/rejected_answer.rs)
- [2026-12-28 22:35] (files) set 5 paths, list now 5
- [2026-12-28 22:37] (status) todo → review
