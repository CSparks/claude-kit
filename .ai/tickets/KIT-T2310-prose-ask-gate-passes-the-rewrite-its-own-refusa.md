---
id: KIT-T2310
title: prose-ask gate passes the rewrite its own refusal suggests: 'When the deploy is done, report here to resume.' is allowed by the reply dry…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-25T08:20:04Z
updated: 2026-12-25T08:36:00Z
---

## Description
prose-ask gate passes the rewrite its own refusal suggests: 'When the deploy is done, report here to resume.' is allowed by the reply dry run, yet it still waits on Chris with no questionnaire (seen while checking KIT-T2289); the advice teaches a prose ask under another verb

kit-bug-shape: cap:bug:prose-ask-gate-passes-the-rewrite-its-own-refusa:1a14e914
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-25 08:20] (created) bug — prose-ask gate passes the rewrite its own refusal suggests: 'When the deploy is done, report here to resume.' is allowed by the reply dry…
- [2026-12-25 08:35] (comment) @claude: Fixed in the Rust port (hook-reply-rules, hook-prose-ask-gate). An order to him to come back ('report here to resume', ' (full comment #1 in ## Notes)
### comment #1 [2026-12-25 08:35] @claude
Fixed in the Rust port (hook-reply-rules, hook-prose-ask-gate). An order to him to come back ('report here to resume', 'report back', 'ping me when', 'check back') is now an ask; the same verbs after a subject pass. The refusal no longer swaps a verb into the reply's sentence: it offers a fixed statement and says anything truly needed is an AskUserQuestion. Tests: hook-reply-rules/tests/report_back.rs (every suggestable wording passes the gate; orders refused; status sentences pass), texts and prose-ask parity tests pass; parity now compares the status only, the text differs on purpose. The JavaScript gate and so 'q gates reply' were not changed (hooks/OFF, replaced at go-live) and keep the old suggestion until then.
- [2026-12-25 08:36] (status) todo → review
