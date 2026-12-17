---
id: KIT-T2018
title: hook-entry-run gate misfire: a t notes call whose quoted prose names hook files (orient dot mjs, gate-digest dot mjs, hooks/hooks.json)…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T17:19:26Z
updated: 2026-12-17T18:13:15Z
---

## Description
hook-entry-run gate misfire: a t notes call whose quoted prose names hook files (orient dot mjs, gate-digest dot mjs, hooks/hooks.json) was refused as running a kit hook entry point; the argument is note text to a kit verb, nothing runs a hook. Also: the gate does not see a scratch node script under target/ that spawns a hook with a stdin payload, which is the act it exists to stop

kit-bug-shape: cap:bug:hook-entry-run-gate-misfire-a-t-notes-call-whose:eb1edb1b
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause of the misfire: the hook-entry matcher judged every quoted argument with a space as a quoted command body; a t notes line with a pipe to tail split its prose at the semicolons, and a piece led by a hook file name read as a run. Fix: the quoted arguments of a kit verb whose output goes nowhere or only to readers (the kit-prose form of the inert-span proof, now exported on its own) are blanked before the matcher; a note piped into a hook, or with a substitution, is still judged. Second half: a scratch script (a path through a target, scratchpad, tmp or temp folder, not a test file) whose code spawns a process or uses the test harness, names a hooks folder and quotes an entry file name is refused under hook-entry-run. Census: 966 kit scripts and hooks judged, 0 refused; my six spawning probes under target refused; a probe that only imports a hooks/lib function passes. Found, not fixed: a hook run inside a substitution in a kit note was not refused before and still is not; filed separately.

## History
- [2026-12-17 17:19] (created) bug — hook-entry-run gate misfire: a t notes call whose quoted prose names hook files (orient dot mjs, gate-digest dot mjs, hooks/hooks.json)…
- [2026-12-17 17:20] (landed) e8fb9cbb tickets: the rules copies per start source and the orientation without the compact copy, measured; the hook-entry gate m
- [2026-12-17 17:59] (status) todo → doing
- [2026-12-17 18:13] (status) doing → review
