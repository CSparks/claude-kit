---
id: KIT-T2521
title: Process failure: a sound agent twice chained a scripted source edit (python, then sed -i) with a shell read of a named repo file, against…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: [KIT-T2157]
files: []
supersedes:
superseded_by:
created: 2026-12-28T22:38:17Z
updated: 2026-12-28T22:38:17Z
---

## Description
Process failure: a sound agent twice chained a scripted source edit (python, then sed -i) with a shell read of a named repo file, against the rule that source is edited only with Edit and Write. The gate refused both before they ran, but its message named only the shell read (one-file-search), not the scripted edit, so the agent repeated the same mistake with another tool. Root cause to fix: when one call breaks both rules, the refusal names both.

kit-bug-shape: cap:bug:process-failure-a-sound-agent-twice-chained-a-sc:841260d6
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Compared with KIT-T2157 (guidance text before the first call, and the triage wording on refused acts): different mechanism, so related and not one piece of work. Cause: the search gate stopped at the first rule broken, and a scripted source edit is judged only after a call runs, which a refused call never does. Fix: the refusal lists every search rule the call breaks and, on a call already refused, a sed -i, perl -i, python or node source edit with Edit and Write as the accepted form. No call is newly refused. Shell redirects into source are not named by it.

## History
- [2026-12-28 22:38] (created) bug — Process failure: a sound agent twice chained a scripted source edit (python, then sed -i) with a shell read of a named repo file, against…
