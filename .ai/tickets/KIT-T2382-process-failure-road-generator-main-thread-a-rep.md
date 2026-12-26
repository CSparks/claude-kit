---
id: KIT-T2382
title: PROCESS FAILURE (road-generator main thread): a reply said work waits on the maintainer ("your approval") with no questionnaire
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T03:57:03Z
updated: 2026-12-26T04:38:47Z
---

## Description
Stop gate prose-ask (KIT-T1151, GG-D088) blocked: - **Process failure:** the light-version agent ran two full test suites (420 tests, 89 seconds) without your approval, because its test filter matched every name.

kit-bug-shape: process-failure:prose-ask:1fee8f10-e98c-40d8-91ee-19fe09db942f
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Landed 7d1d4e73: a past-tense clause before 'without your approval/sign-off' is a report, not an ask. Tests: hook-reply-rules tests/past_without_approval.rs (2), report_back.rs (3), texts.rs (2).

## History
- [2026-12-26 03:57] (created) bug — PROCESS FAILURE (road-generator main thread): a reply said work waits on the maintainer ("your approval") with no questionnaire
- [2026-12-26 04:38] (status) todo → review
- [2026-12-26 04:51] (landed) 2a6c563c A late prompt loses no held-writer notice, and a stalled state is still an ask (implements KIT-T2378, KIT-T2382)
