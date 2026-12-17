---
id: KIT-T2022
title: hook-entry-run gap: a hook run inside a command substitution in a quoted argument (t notes X "$(node hooks/agent-roster.mjs < p.json)") is…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T18:13:13Z
updated: 2026-12-17T18:47:18Z
---

## Description
hook-entry-run gap: a hook run inside a command substitution in a quoted argument (t notes X "$(node hooks/agent-roster.mjs < p.json)") is not refused; the quoted-body judge reads $(node as no runtime word

kit-bug-shape: cap:bug:hook-entry-run-gap-a-hook-run-inside-a-command-s:b205f0f7
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: a substitution inside a quoted argument was judged as part of the quoted text: the quoted body reader split it into words, and the word after the opener read as the dollar-paren word, not node, so no runtime was seen. Fix: a new shell-substitutions library finds every substitution the shell runs (bare or inside double quotes, never inside single quotes or after an escape) and judges each body as its own line, nested ones too; once judged, a substitution inside double quotes is cut to a plain word so the surrounding note reads as prose. The substitution-end helper moved there from the copy-target parser, which now imports it. Census of two weeks of transcripts: 63,335 shell commands, 1,627 with a substitution; 6 judged to run a hook, the same 6 as before the change, none added. Kit scripts check: 967 judged, 0 refused.

## History
- [2026-12-17 18:13] (created) bug — hook-entry-run gap: a hook run inside a command substitution in a quoted argument (t notes X "$(node hooks/agent-roster.mjs < p.json)") is…
- [2026-12-17 18:47] (status) todo → doing
- [2026-12-17 18:47] (status) doing → review
