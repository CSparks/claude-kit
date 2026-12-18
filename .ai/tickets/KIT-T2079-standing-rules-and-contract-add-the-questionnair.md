---
id: KIT-T2079
title: Standing rules and contract: add the questionnaire summary-only rule (KIT-D204) once the other writer lands rule-block.mjs and CLAUDE.global.md
type: feature
status: todo
priority: medium
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-18T03:53:11Z
updated: 2026-12-18T03:53:11Z
---

## Description
KIT-D204 is recorded and gated (check question-summary-only, landed under KIT-T2071, which is in review for the gate), but its standing-rules line and contract text are not in: hooks/lib/rule-block.mjs and user-config/CLAUDE.global.md hold another writer's uncommitted edit (the realism rule, written 2026-12-17 21:04; agents/*.md re-synced with it). KIT-T1875 and KIT-T1963 are other rules. When that writer lands: (1) in hooks/lib/rule-block.mjs RULES, after the line 'The plain summary is reply text, directly above AskUserQuestion, never inside it, repeated on a resend; recommended option first.', add exactly: 'The message carrying a questionnaire holds only the decision (what is decided, each option effect and cost, the recommendation); no triage, slip note, gate report or receipt: those wait for the first reply after the dialog.' Then node scripts/sync-rule-block-agents.mjs and node hooks/rule-block.test.mjs. (2) In user-config/CLAUDE.global.md, QUESTIONNAIRE PROTOCOL, after the sentence ending 'no question embeds or repeats the summary.', add: 'The message carrying the questionnaire holds nothing else (KIT-D204): no block triage, process-failure note, hook or gate report, landing receipt or status of other work; an owed triage or receipt waits for the first reply after the dialog, and a resend after a refused questionnaire repeats only the decision summary. The question gate question-summary-only refuses a kept summary that does.' (3) In the HOOK CONTRACT bullet 'Triage every block', after 'Say which in the next reply, before anything else', add: '; a message carrying a questionnaire is never that reply (KIT-D204)'. Then commit by explicit paths and publish.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2071, KIT-T1875, KIT-T1963

## History
- [2026-12-18 03:53] (created) feature — Standing rules and contract: add the questionnaire summary-only rule (KIT-D204) once the other writer lands rule-block.mjs and CLAUDE.global.md
