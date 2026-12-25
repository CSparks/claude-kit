---
id: KIT-T2289
title: PROCESS FAILURE (groovegrid main thread): a reply said work waits on the maintainer ("tell me") with no questionnaire
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T18:40:17Z
updated: 2026-12-25T08:20:59Z
---

## Description
Stop gate prose-ask (KIT-T1151, GG-D088) blocked: When the deploy is done, tell me here to resume.

kit-bug-shape: process-failure:prose-ask:018ffa8b-3bf6-4845-978f-f6b5c7dab0ad
first seen in groovegrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: the closing reply of a pause asked Chris in prose to report the deploy, instead of asking by questionnaire when to resume. Corrected the same turn by a questionnaire, which Chris answered. Prevention not dispatched yet: every session is paused for the hook deploy; the GrooveGrid session dispatches it when work resumes.
### comment #1 [2026-12-25 08:20] @claude
Checked: the reply dry run already refuses the sentence, names the phrase 'tell me', quotes it and offers a rewrite (q gates reply --draft). No earlier point exists than a dry run of the draft; the miss was not running it. No code change. One gap found and filed apart: the suggested rewrite 'report here to resume' passes the gate.

## History
- [2026-12-24 18:40] (created) bug — PROCESS FAILURE (groovegrid main thread): a reply said work waits on the maintainer ("tell me") with no questionnaire
- [2026-12-25 08:20] (comment) @claude: Checked: the reply dry run already refuses the sentence, names the phrase 'tell me', quotes it and offers a rewrite (q g (full comment #1 in ## Notes)
- [2026-12-25 08:20] (status) todo → review
