---
id: KIT-T2042
title: orient.test red on main: 5 KIT-T071 cases (SESSION resume gist and pointer, ROADMAP gist and pointer, decisions gist) and in the checkout…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T20:31:43Z
updated: 2026-12-17T21:15:19Z
---

## Description
orient.test red on main: 5 KIT-T071 cases (SESSION resume gist and pointer, ROADMAP gist and pointer, decisions gist) and in the checkout also KIT-T718 (retired agent listed with handoff lines); on an export of 0df86ddc the test fails 13, with the KIT-T2039 fitter and discovery changes 5, none new; likely cause, not checked: the test orientation carries the standing rules (old registration path, rules now about 6 KB) so the fitter must cut the SESSION, ROADMAP and decisions blocks

kit-bug-shape: cap:bug:orient-test-red-on-main-5-kit-t071-cases-session:734d5b55
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-17 20:31] (created) bug — orient.test red on main: 5 KIT-T071 cases (SESSION resume gist and pointer, ROADMAP gist and pointer, decisions gist) and in the checkout…
- [2026-12-17 20:36] (status) todo → doing
- [2026-12-17 20:55] (comment) @claude: Cause per case. (1-5) The five KIT-T071 cases (SESSION gist and pointer, ROADMAP gist and pointer, decisions gist): the  (full comment #1 in ## Notes)
### comment #1 [2026-12-17 20:55] @claude
Cause per case. (1-5) The five KIT-T071 cases (SESSION gist and pointer, ROADMAP gist and pointer, decisions gist): the test ran orient.mjs with no rules-apart flag, the old registration, so the 5,998-byte standing rules sat inside the orientation; the fixture's other blocks are 4,107 bytes, 10,105 in all against 9,244 usable, so the second pass cut every listed block to its header and the gist lines went. On the registered path (orient.mjs --rules-apart) the same fixture prints 4,188 bytes and nothing is cut. (6) KIT-T718 (retired agent with handoff lines): the same old path plus a 179-byte '!! dispatch: 1 open proposal(s)' line read from the live kit checkout's dispatch ledger (notices.mjs calls dispatchLine([root, KIT_ROOT]) and KIT_ROOT is the checkout), 9,821 bytes: cutting the q search guide leaves it 83 over, so the OPEN block was cut to 2 rows and lost the Next/State lines. A git-archive export has no ledger, so no line, so the case passed there. Old path in live use: hooks.json registers orient.mjs and gate-digest.mjs with --rules-apart on every start; 6 of 7 sessions with an orientation in the last day have no rules-start heartbeat, i.e. started before b608316b and run the old snapshot until they restart. One of them (pits-compression f14cdc59) printed 13,902 bytes at compaction and spilled to a file: rules 5,998 plus the never-cut blocks exceed 9,244, which no change inside the cutting order can fix. Also found: the test's two process.env isolation lines (no kit store, no data-sync alert) never reached the spawned hooks, since the harness copies process.env at import. Fix: every orient call in orient.test.mjs goes through one wrapper that passes the rules-apart flag and both isolation variables; no check removed; the budget check no longer strips the rule block (stricter). Result 46 passed, 0 failed; the token budget case is 4,197 of 4,200 chars.
- [2026-12-17 20:58] (landed) ac4b80e8 orient.test runs every orientation as the registered start does: rules apart, no kit store, no data-sync alert (implemen
- [2026-12-17 21:15] (status) doing → review
