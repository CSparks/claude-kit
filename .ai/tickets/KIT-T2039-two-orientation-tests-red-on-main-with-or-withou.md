---
id: KIT-T2039
title: two orientation tests red on main, with or without the KIT-T2038 change: orphan-shells (orient lists a shell older than 30 minutes as…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T20:07:26Z
updated: 2026-12-17T20:31:55Z
---

## Description
two orientation tests red on main, with or without the KIT-T2038 change: orphan-shells (orient lists a shell older than 30 minutes as ORPHAN with its id) and orient-live-own (this project's live agent with no roster row still shows); both passed at 1846fdd2 and 1c5c30be; suspect, not checked: the framework-drift list added to the session start in 61ce3131 pushes the orientation past its budget or cuts those rows

kit-bug-shape: cap:bug:two-orientation-tests-red-on-main-with-or-withou:3112ab87
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Guess checked and half right. Cause, three parts. (1) Test environment: the framework-drift census scans the folders beside every registered project; a test repo sits directly in the system temp folder, so every orientation test scanned all of Temp and listed 30 to 34 leftover rapid-game checkouts from other test runs plus 22 unread paths (about 1.1 to 1.8 KB, a block the fitter never shortens). That alone made orphan-shells red (its ORPHAN row was cut). (2) Real sessions: the fitter cut this project's In-flight agents before the open-work list, SESSION.md, the stale-SESSION and fresh-commit notices; on pits-compression the In-flight blocks printed 1 of 5 rows each. (3) orient-live-own runs the old registration path (standing rules inside the orientation, now 5998 bytes): every permitted cut still leaves 9417 bytes against the 9244 budget, and the In-flight cut only shaved 67 bytes off a text that overflowed anyway. Fix: discovery never scans the system temp folder as a folder of projects (a project registered there still has its own submodule checked); the fitter cuts the In-flight blocks last, and only when that cut makes the text fit. Nothing Chris chose to keep is cut more, the budget is unchanged. Measured on pits-compression after the change: printed 9289 bytes with the cost line, both In-flight blocks whole (5 of 5 rows), framework drift 324 bytes whole.
### comment #1 [2026-12-17 20:36] @claude
Correction: the order change makes these blocks yield before this project's In-flight agents, which before yielded after them: Open work, .ai/SESSION.md, the SESSION.md-is-stale notice and the fresh-commits notice. On the stored pits-compression text (rules removed, 13,974 bytes fitted to 9,220) that costs 1 line of SESSION.md and 6 lines of open work; accepted by the coordinator under KIT-D199 and KIT-D200.

## History
- [2026-12-17 20:07] (created) bug — two orientation tests red on main, with or without the KIT-T2038 change: orphan-shells (orient lists a shell older than 30 minutes as…
- [2026-12-17 20:08] (status) todo → doing
- [2026-12-17 20:31] (status) doing → review
- [2026-12-17 20:32] (landed) 3194c46f orientation: this project's In-flight agents yield last and only when that buys the fit; the drift census never scans th
- [2026-12-17 20:36] (comment) @claude: Correction: the order change makes these blocks yield before this project's In-flight agents, which before yielded after (full comment #1 in ## Notes)
