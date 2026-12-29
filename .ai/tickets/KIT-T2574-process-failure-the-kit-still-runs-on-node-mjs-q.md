---
id: KIT-T2574
title: Process failure: the kit still runs on Node .mjs. q, t, cap and other kit scripts are .mjs under node (bin/q execs node scripts/q.mjs);…
type: bug
status: doing
priority: high
milestone:
labels: [kit-bug]
links: [KIT-D242]
files: []
supersedes:
superseded_by:
created: 2026-12-29T16:26:50Z
updated: 2026-12-29T16:38:05Z
---

## Description
Process failure: the kit still runs on Node .mjs. q, t, cap and other kit scripts are .mjs under node (bin/q execs node scripts/q.mjs); only hooks are being ported (KIT-T2283). Root cause: the Rust port's scope stops at hooks, so every session still runs .mjs. Maintainer: 'If you're using .mjs instead of rust for anything in Claude Kit, that's a process failure.'

kit-bug-shape: cap:bug:process-failure-the-kit-still-runs-on-node-mjs-q:33ddb2d1
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] The standing-rules block and every agent definition say the kit is Rust only
- [x] The ticket holds the inventory of every .mjs that still runs and the port order
- [ ] q runs as a Rust program for every verb, its output equal to the .mjs on real command lines, and its .mjs files are deleted
- [ ] t and cap run as Rust programs the same way, and their .mjs files are deleted
- [ ] Every other row of the inventory is ported or has a ruling that it stays

## Plan
1.

## Notes
### Inventory, 2026-12-29 (tracked files at 5d97717c)

1,157 `.mjs` files that are not tests (91,209 lines) and 870 tests or test helpers (88,382 lines).

| Folder | Files | Lines | Runs today as |
|---|---|---|---|
| scripts/ (top level) | 209 | 21,506 | the commands below, and the libraries they load |
| scripts/broker/ | 243 | 16,491 | `builds`, the cargo shims, broker, submit, wait |
| scripts/build-sweep/ | 22 | 2,070 | the scheduled task claude-kit-build-sweep, 03:30 daily |
| scripts/triage/, t/, move-lines/, land-patch/, restore-tree/, contract-rules/, test-runner/ | 38 | 2,723 | parts of the commands of the same name |
| hooks/lib/ | 280 | 21,235 | libraries of the commands; most have a Rust twin that the hook service uses |
| hooks/ (top level) | 71 | 6,544 | libraries still loaded by a command (`q gates` loads the dispatch files), and leftovers of the port |
| hooks/legacy/ | 217 | 16,063 | nothing live: the reference of the port, loaded by the parity tests |
| hooks/service-module/ | 3 + module.js, client.js, wiring.js | 231 | loaded.mjs is the one command in hooks.json, once per session start |
| server/ | 42 | 2,496 | the web page's API, a resident process; q-server.mjs is a second one |
| rust/ | 23 | 1,372 | parity tests only: they ask the JavaScript for the expected answer |
| ui/ and bootstrap.mjs | 9 | 478 | the web page build, and the first install |

**Started by something other than an agent's shell call:** hooks.json (loaded.mjs); settings.json (statusline.mjs);
bin/build-shims (broker/build-run.mjs, on every cargo call that the Rust runner does not carry out); the scheduled sweep;
.githooks (hydrate-db.mjs); package.json (publish, service restart, tests, ui); the Rust service itself (hydrate-db, hydrate-fill,
kit-bug, asked-again, review-lapse and others, by name in rust/crates); and `node scripts/…` lines in commands/, skills/, agents/.
~/.claude/statusline-usage.mjs is outside the kit repo.

**Cannot be Rust:** module.js, client.js and wiring.js in hooks/service-module. Claude Code loads them into its own process and takes
only JavaScript there. The web page's own code in ui/ runs in a browser. Both need a line of his, since the ruling says "anything".

### Calls in the last 5 days of transcripts (Bash calls only)

| Command | Calls | Of which |
|---|---|---|
| q | 135,290 | code 83,142, lines 36,269, file 5,261, show 4,633, sym 2,904, fts 2,017, gates 850, recent 36, inbox 27 |
| builds | 19,254 | |
| t | 7,200 | notes 2,926, session 1,082, decide 639, new 454, note 408, comment 279, status 263 |
| cap | 614 | bug 492, feature 47 |
| gate-strictness | 464 | |
| asked | 194 | |
| claims | 61 | |
| land-patch 37, move-lines 29, code-graph 28 | 94 | |

### Port order

1. q, by verb in call order: code, lines, file, show, sym, fts, gates, then the rest.
2. t, then cap. (`builds` is called more often than either; the order here is the one in the brief.)
3. builds and the cargo shims' Node runner: the runner exists in Rust (kit-build), the readout does not.
4. gate-strictness, asked, claims, land-patch, move-lines, code-graph, duplicates, rem, restore-tree, deck-deploy.
5. What the service starts by itself: hydrate-db, hydrate-fill, kit-bug, asked-again, review-lapse; then loaded.mjs, statusline, .githooks.
6. The build sweep, broker, submit and wait.
7. The publisher, bootstrap, init-project, index-tickets, survey and the other maintenance scripts.
8. The web page's server.
9. The JavaScript tests and hooks/legacy: a parity test keeps its JavaScript until the port it proves is accepted, then both go.

### How a command moves

- One program for each command, `kit-<name>`, never `q.exe`: a `q.exe` beside `q.cmd` would win on every PATH.
- The program answers the verbs it has and hands any other to the `.mjs` of the same copy. The list of handed-over verbs is the
  countdown, kept below.
- The shim runs the program when the published copy holds it, and the `.mjs` when it does not.
- An `.mjs` is deleted when nothing imports it. q-lib.mjs, for one, is imported by the server and by t.
- Agreement is measured by running real command lines from the transcripts through both and comparing output, error text and exit code.

Step 1, 2026-12-29: rust/crates/kit-q answers code, sym, file and lines; every other verb goes to scripts/q.mjs.
Agreement on real command lines from the transcripts: lines 200 of 200, code 279 of 281 answered (1 more handed over), sym 71 of 71, file 85 of 85. Of the two others in code one differed only in the path of the scratch index and one, on rapid-game, answered in Rust while the Node run printed "(no results)" beside a lock notice.
Hand-written option set: 104 of 107. The three others: two count one hit more because the shared index held old text of hooks/legacy/progress-store.mjs and the Rust read the file; one is `lines --clean-room`, where the .mjs ends its refusal with a stray word "true" and the Rust does not.
Index content built by each program: 8,380 files and 66,193 symbols compared, none differ. A full build of the claude-kit index took 34 s, GrooveGrid 12 s, on a loaded machine.
Warm calls against the live command with its resident server, loaded machine: about the same (GrooveGrid 0.7 to 1.3 s against 0.45 to 0.6 s; claude-kit 0.4 to 1.2 s against 0.5 to 1.5 s).
Verbs still handed over: show, fts, gates, recent, inbox, open, topics, --help and the rest. code-index-sweep.mjs is still started by node.

Live since 2026-12-29 (runtime 08f9679a): bin/q and bin/q.cmd start kit-q. Way back: npm run publish:back to 790cbd31, whose copy holds no kit-q, so the launchers run its script. The final build was compared again: 381 fresh real calls (code 62, sym 50, file 37, lines 232), all the same. No q .mjs can go yet: q.mjs answers the verbs not ported and CLAUDE_KIT_LIVE=1, and q-lib.mjs is loaded by t, begin-task, index-tickets, the server and others.

Step 2, 2026-12-29: q show runs in Rust. 1,015 of the 1,130 real calls of the last 5 days were compared: 1,014 the same, 1 handed over, none different. 325 written cases, 240 of them decisions, are the same too. Median 40 ms against 201 ms.
Handoff. Still under node, with the calls of 5 days: q fts 2,017, q gates 850, q recent, inbox, open, topics, sessions, sql, verify, --help and every rarer verb; a code pattern Rust cannot compile; an unknown option, which files a gap ticket; code-index-sweep.mjs once a day; t, cap, builds and the rest of the inventory.
Next is q fts. It reads the work-item database, which hydrate-db.mjs, hydrate-sync.mjs, db-parse.mjs and db-engine.mjs fill; the Rust reads that database (kit-store/src/cache) and does not fill it. Port the filling first: fts, open, recent, inbox and the hook service all stand on it.
t waits: scripts/t.mjs and scripts/t-verbs.mjs hold another writer's uncommitted edits.
The line for the global contract is not written: user-config/CLAUDE.global.md holds another writer's edits.
How to add a verb: its name in ANSWERED (rust/crates/kit-q/src/entry.rs), its module, then compare real command lines from the transcripts in both programs (output, error text, exit code) before npm run publish:runtime.

Corrections after a review, 2026-12-29.
Way back: `npm run publish:back` does not bring the .mjs back once two copies with kit-q.exe were published. The switch is CLAUDE_KIT_LIVE=1 for one shell, or a revert of bin/q and bin/q.cmd (3a737e07) for everyone.
Shared index: until now each program saved the changed paths in another order, so each refreshed again after the other, and a whole build left a 64 MiB trigram buffer set in the index file. Both are fixed; claude-kit, GrooveGrid, road-generator and groundswell hold the same bytes of saved state after either program.
Deliberate differences: `lines --clean-room` leaves out the stray word "true" that the .mjs prints after its refusal; a code search with no three-letter part reads the files, where the .mjs reads the text saved in the index, which can be old (KIT-T2580).
What the verbs write besides the index: its last-use time, in both programs. The search log is written by a hook, not by q.
Every time given in these notes was taken with other builds running, so none is a result; measure again on a quiet machine.

## History
- [2026-12-29 16:26] (created) bug — Process failure: the kit still runs on Node .mjs. q, t, cap and other kit scripts are .mjs under node (bin/q execs node scripts/q.mjs);…
- [2026-12-29 16:37] (comment) criterion added: The standing-rules block and every agent definition say the kit is Rust only
- [2026-12-29 16:37] (comment) criterion added: The ticket holds the inventory of every .mjs that still runs and the port order
- [2026-12-29 16:37] (comment) criterion added: q runs as a Rust program for every verb, its output equal to the .mjs on real command lines, and its .mjs files are deleted
- [2026-12-29 16:37] (comment) criterion added: t and cap run as Rust programs the same way, and their .mjs files are deleted
- [2026-12-29 16:38] (comment) criterion added: Every other row of the inventory is ported or has a ruling that it stays
- [2026-12-29 16:38] (status) todo → doing
- [2026-12-29 16:38] (comment) ticked: The standing-rules block and every agent definition say the kit is Rust only
- [2026-12-29 16:38] (comment) ticked: The ticket holds the inventory of every .mjs that still runs and the port order
