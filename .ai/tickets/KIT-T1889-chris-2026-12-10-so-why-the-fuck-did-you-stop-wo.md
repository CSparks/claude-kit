---
id: KIT-T1889
title: Chris 2026-12-10: 'So why the fuck did you stop working overnight?' RDG-D024 (loop never stops until he says stop) was broken: turns ended…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-10T15:32:56Z
updated: 2026-12-10T15:32:56Z
---

## Description
Chris 2026-12-10: 'So why the fuck did you stop working overnight?' RDG-D024 (loop never stops until he says stop) was broken: turns ended on landing reports with agents idle and the loop not running. The open-fault-dispatch gate only fires on a closing reply naming faults; no gate holds a turn that goes idle while a signed loop has nothing running and no wakeup scheduled. Build: when D024 or an equivalent never-stop ruling is in force, a Stop with no live agent and no scheduled wakeup is held once and told to dispatch the next loop round or schedule a wakeup.

kit-bug-shape: cap:bug:chris-2026-12-10-so-why-the-fuck-did-you-stop-wo:c807d1f0
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-10 15:32] (created) bug — Chris 2026-12-10: 'So why the fuck did you stop working overnight?' RDG-D024 (loop never stops until he says stop) was broken: turns ended…
