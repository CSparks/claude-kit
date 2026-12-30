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

For the q porting session: at 12:25 on 2026-12-29 rust/crates/kit-q/Cargo.toml line 10 named hook-dispatch-rules.workspace = true, which rust/Cargo.toml [workspace.dependencies] lacks, so no cargo call in the workspace loaded. The KIT-T2585 writer changed only that line to hook-dispatch-rules = { path = "../hook-dispatch-rules" } (the form hook-dispatch-guard uses), left uncommitted with the rest of kit-q.
### comment #1 [2026-12-29 19:39] @claude
Loader (KIT-D243): d1189f87 landed 'kit-hook claude <event>', the client that replaces hooks/service-module, published, loaded by nothing yet. Amends KIT-D218: one program start per event, never one per check. Proved in a real headless Claude Code 2.1.358 with a stand-in for the model: every event judged, a refusal, a changed input, 28,018 characters of start text whole; program missing, program that fails and service missing each refuse the call and let the turn end. Waits for its timing on a quiet machine before hooks.json is switched. The earlier note 'cannot be Rust: module.js' is superseded.
### comment #2 [2026-12-29 19:58] @claude
Handoff (KIT-T2574, KIT-D243). Done and pushed: `kit-hook claude <event>` and its tests. Nothing loads it: hooks/hooks.json on main still loads the JavaScript loader.

THE SWITCH IS WRITTEN AND NOT COMMITTED (a publish takes HEAD live for every session): hooks/hooks.json, scripts/publish-wiring.mjs, scripts/publish-programs.test.mjs, hooks/gate-wiring.test.mjs, rust/crates/hook-service/tests/claude_wiring.rs. They are one commit, tests green. Before it:
1. Timing on a quiet machine: `node quiet.mjs` in C:/Users/Chris Sparks/AppData/Local/Temp/t2574 (164 s; it sorts rounds with no compiler running from the others; needs hooks/service-module and the published copy d1189f87). So far 36 rounds, none quiet. UNDER LOAD, so no result, medians loader / kit-hook: PreToolUse Bash 11 / 57 ms, Read 9 / 49, PostToolUse 12 / 53, prompt 22 / 73, Stop 50 / 75, session start 100 / 195; 40 calls at once 192 / 702 ms. A bare program start (hostname.exe) took 47 ms in the same minutes, so the gap is the program start, not the client.
2. A plugin folder that is a plain copy holds no bin/kit-hook, and then every wired call is refused. On this PC 0.1.100 links to runtime/current, so it is there. A plugin update makes a plain copy until scripts/dev-link.mjs runs again, and so does a fresh install or the Mac (not checked). The JavaScript loader found the program through runtime/current whatever the plugin folder was. The Codex lines have a launcher for that (hooks/codex/kit-hook.cmd, .sh); a launcher costs a second program start.
3. A step back (publish:back) to a copy older than d1189f87 refuses every call of a session that has the new lines.
Changes the switch brings: in auto mode a background shell call without its model tag is refused once with the fields to send (KIT-T2532 meant that; the loader never sent permission_mode, so it never took effect); SubagentHandback calls reach crate-check-handback, which the loader never sent; a notice of the service repeats with each prompt, not once a session.
Not checked: that Claude Code ends the hook program when the person stops a turn. When it does, the service gives up the wait (tested).

After the switch: delete hooks/service-module (test-session.mjs is used by no other test now), tests/module_events.rs, the comments that name it in proof.rs, session_env.rs, lib.rs; rewrite the lines about it in rust/README.md, README.md, hooks/legacy/README.md. hooks/README.md is another writer's open file.

Web page: Leptos, client-side only. It renders plain HTML with the class names there are, so the 1,304 lines of CSS and the look stay; its router covers the nested routes of App.tsx; it builds with cargo and wasm-bindgen, both installed here, with no tool of its own. Dioxus aims at desktop and phone apps and wants its own dx tool, which nothing here needs. 4,418 lines of TypeScript and 2,541 of server .mjs, which is JavaScript in the kit too. A browser starts WebAssembly through a small generated .js file: that one stays, written by the build and never by hand. Not measured: the wasm build time against the five-minute limit of a publish.

Then q fts (first port the filling of the work-item database: hydrate-db, hydrate-sync, db-parse, db-engine; 1,024 calls in 6 days, --any 291, --limit 49, --project 41) and the dry runs of q gates (--draft, --check, --check-text), which start hooks/*.mjs today. Not started.

2026-12-29 14:07, from the marblequest session: the uncommitted hooks/hooks.json of 13:36 (new command lines, hooks module removed) switched the kit's checks off in three running sessions (claude-kit 13:35, road-generator 13:35, marblequest 13:37 to about 14:05), because Claude Code watches that file. Agent a5008c74 wrote the committed version back at 14:04; the new wiring is kept whole at D:/dev/claude-kit/rust/target/hooks-command-wiring-saved-a5008.json. Test it in a copy or a session of its own before writing it to hooks/hooks.json again. See KIT-T2597.
### comment #3 [2026-12-29 20:23] @claude
CORRECTION to comment #2, blocker 2 (found 2026-12-29 in an isolated session with its own settings folder and a directory marketplace, Claude Code 2.1.358). Claude Code reads hooks.json from the marketplace folder and sets CLAUDE_PLUGIN_ROOT to it, NOT to the installed copy under plugins/cache. On this PC that folder is D:/dev/claude-kit, whose bin holds no kit-hook. So ${CLAUDE_PLUGIN_ROOT}/bin/kit-hook does not start here: every new session would have refused every call (ENOENT, onFailure block), and no start text would have come. The statement 'on this PC it is there' was wrong. With the two programs beside the plugin folder the same lines judged everything: branch refused, plain call ran. The lines must reach the program of the published copy (as hooks/codex/kit-hook.cmd does, at the cost of a second program start, or by another place a line can name). The new wiring now rests in rust/crates/hook-service/wiring/claude.json, which no session reads.
### comment #4 [2026-12-30 00:50] @Claude
Loader swap (KIT-D243) ON HOLD, do not switch: it would bring back a program start per check, which KIT-T2283 removed. Put to the maintainer 2026-12-29 (keep the loader recommended); no ruling yet. His words: 'This was a massive fucking effort earlier last week.'

The automated commit review named four points in the Rust database fill (a300d0e5). All four held and are fixed.

- One store could replace or drop another's item of the same id. Rows now carry the scope of the store that holds the file, and a write is refused while another store holds the id. The store whose key the id carries is its owner and takes the id back. A refused file is made due again when the owner drops the id. Checked on this machine's stores: no store holds an item under another project's key today, so no row changed.
- A file that is there and cannot be read now fails the refresh, after the readable ones are committed. It stays due, the failure mark is left and the watcher tries again. A file that is gone is no failure. While such a failure stands, a query says the database did not answer, as it does for a held lock.
- A planned row is written only while the file's time and size are those it was read at. Else the file is read again.
- Links are deduplicated through a set that keeps the order. No size or time limit: no store here needs one.

Deliberate differences from scripts/hydrate-sync.mjs, which still has the first three faults and still writes this database until `q`, `t` and `cap` stop using it: an item's scope is that of its store and not the prefix of its id; a held id is not taken by a stranger; an unreadable file fails the run after the others are written, where the JavaScript stops before it writes any.

2026-12-30, commit review of the http loader work: two HIGH points are conditions before any switch: events at the door are not authenticated (door/mod.rs), and the fixed port does not prove who listens (wiring/claude-http.json); one MEDIUM: session environment saved by broad prefixes (sessions.rs). Sent to the loader agent, which also reports whether the route is live in the published service. If http hooks cannot prove the listener, the choice between a program start per check and that risk goes to Chris.

2026-12-30, marblequest: a writer handed back while its own compile check was unfinished (sky_throw.rs, first run was a compile error and cost a 386 s build slot). crate-check-handback exists for this, but the present loader never sends SubagentHandback events (comment #2); so the prevention comes with the new wiring: prove that event in the isolated session too.

2026-12-30, second commit review of the loader work: caller accepted by program name (door/peer.rs), a taken port only warned about, a live door accepted on another port (door/keep.rs). Sent to the loader agent; the threat model is bounded: other users' programs, stray local clients and web pages; not a program of the same user, which can rewrite the hook settings anyway. Still conditions before the switch.

### Claude Code's events by http, without JavaScript and without a program per check (2026-12-30)

NOT READY TO SWITCH: the listener cannot be proved within a turn (see "Open"). hooks/hooks.json is unchanged, no published copy holds the door, `rust/target/proved-hooks.json` is not written.

**Threat model.**
1. The door must stop another user's program, a stray local program or web page, and anything that guesses.
2. A program of the same user can rewrite the hook lines themselves, so no design here stops it, and none is built against it.
3. Claude Code believes whatever answers at the address of an http hook line, so the kit has to notice a stranger at the port itself.

**What Claude Code 2.1.358 does (real session, own settings folder, stand-in model).**
- http works for PreToolUse, PostToolUse, PostToolUseFailure, UserPromptSubmit, PreCompact, SubagentStart, SubagentStop, Stop and SessionEnd. SessionStart takes only a command.
- PreToolUse by http can refuse a call and change its input. Stop and SubagentStop can block. Added text works, at most 10,000 characters a field; two lines carry two parts.
- The start text comes by `kit-hook door SessionStart n/8`: 8 program starts per session start.
- A header can carry a value of Claude Code's own environment (allowedEnvVars). Not used: that value would have to be put in the user's settings or environment, where every shell of a session reads it.

**Each failure.**
| case | what happens |
|---|---|
| service dies | the door has it started again; in the trial no hook line failed |
| door dies | the service starts it again (looks each second); a call in between is refused (onFailure block), none passes; in the trial no hook line failed |
| both gone | tool calls are refused; prompts go through; the next prompt or session start starts the door |
| closed port, status 500, no JSON, time-out | PreToolUse refuses the call. The prompt goes through. Stop and SubagentStop are not judged |
| no onFailure on the line | every call would run unchecked: the wiring sets it and the publisher demands it |
| stranger has the port at a session start or a prompt | the prompt is refused, nothing reaches the model. Deliberate lockout; way out: end the program the message names |
| stranger takes the port within a turn, after the door died | BELIEVED until the next prompt: an unlawful call ran in the trial. The next prompt is refused |
| stranger while the door lives | cannot get the port; one that listens on every address gets none of its connections |
| caller is not the recorded Claude Code, or another user's | 403, nothing judged |
| web page | 403 (Origin, Host, content type) |
| macOS, Linux | the caller cannot be told yet, so EVERY call is refused; also no handover between doors |

**Cost.** One PreToolUse, median of 60, debug build, processor about 42 % busy just after the run and other builds running, so indicative only: by the door 9.5 ms, by a program (`kit-hook`) 27 ms. The live JavaScript module starts no program per event either; its time is not measured.

**Open.**
- The gap within a turn. Three ways: the door for everything; `kit-hook` for everything (proves the service by its token); `kit-hook` for PreToolUse alone and the door for the rest.
- Windows only. The hooks file is one for all machines.
- Not checked: a changed input in auto mode (the documentation says an http hook's change may be refused there once); sessions already open when the file changes (they are on record from their next prompt); Claude Code run by node or as administrator; HTTP_PROXY set.
- GH_TOKEN, GITHUB_TOKEN and the proxy variables are not kept on disk. No Rust code reads them; a `git fetch` of a hook behind a proxy would lose it.

**Still JavaScript or Node.** Live: `hooks/service-module/*.js` in every session (no program per event) and `loaded.mjs`, one Node start per session start. `scripts/publish-wiring.mjs` too.

**Switch, once decided.** 1. Publish a copy with the door. 2. `cargo test -p hook-service --test claude_http_trial the_published_copy -- --ignored`, which writes the proof. 3. Put the text of `rust/crates/hook-service/wiring/claude-http.json` in hooks/hooks.json. 4. Adjust hooks/gate-wiring.test.mjs, then remove hooks/service-module. Way back: the committed hooks.json. A step back to a copy without the door while the new wiring is live refuses every call.

Commits: 8fc8b480, e668b1db and the one after it that records the caller.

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
- [2026-12-29 19:39] (comment) @claude: Loader (KIT-D243): d1189f87 landed 'kit-hook claude <event>', the client that replaces hooks/service-module, published,  (full comment #1 in ## Notes)
- [2026-12-29 19:58] (comment) @claude: Handoff (KIT-T2574, KIT-D243). Done and pushed: `kit-hook claude <event>` and its tests. Nothing loads it: hooks/hooks.j (full comment #2 in ## Notes)
- [2026-12-29 20:23] (comment) @claude: CORRECTION to comment #2, blocker 2 (found 2026-12-29 in an isolated session with its own settings folder and a director (full comment #3 in ## Notes)
- [2026-12-30 00:50] (comment) @Claude: Loader swap (KIT-D243) ON HOLD, do not switch: it would bring back a program start per check, which KIT-T2283 removed. P (full comment #4 in ## Notes)
- [2026-12-30 08:44] (landed) a300d0e5 The work-item database is filled in Rust, inside the service: a store change starts no Node (implements KIT-T2574, KIT-D
