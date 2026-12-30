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

2026-12-30 04:10, loader hand-back: door written and tested, NOT live (nothing published, hooks.json untouched). Open: a stranger taking the port mid-turn after the door dies is believed until the next prompt. Options for Chris after 9 AM: door for everything / a program for every event / program for PreToolUse only and door for the rest (agent's recommendation, one program start per tool call). First the agent tries a listening socket shared by door and service, which would close the gap without program starts. Windows only so far.

2026-12-30, commit review of the t port: archive_done_to from config.yml can point outside the store (kit-t/src/status.rs). Sent to the commands agent: one checked helper for every path read from config.yml, refuse outside .ai.

2026-12-30: published copy c5f50a62 runs t in Rust (bin/kit.exe). Way back: npm run publish:back (returns to 49709ee3, whose bin has no kit.exe, so bin/t starts scripts/t.mjs again by itself).

2026-12-30, review of the shared-socket commit: the service token goes to an unproved peer on a stale lease's port (door/spare.rs is_held, port_of_service, Spare::take). Sent to the loader agent: one helper, health proof first, test with a stranger. Condition before any switch.

### The gap within a turn: the listening socket shared by door and service (2026-12-30)

This replaces, in the section above, the rows "door dies" and "stranger takes the port within a turn", the line "The gap within a turn" under Open, and "no published copy holds the door". Commits 00f0231e (shared socket) and 59a53abe (proof before token). Not published by this agent, hooks/hooks.json unchanged, `rust/target/proved-hooks.json` not written.

**How.** The service holds a duplicate of the door's listening socket. The port stays bound while either process lives, calls wait in the kernel's queue meanwhile, and the next door takes the port from the service. If no door can start, the service closes the waiting connections, so calls are refused at once.

**Trials (real Claude Code sessions, own settings folder, stand-in model).**
- Door killed within a turn, a stranger trying for the port from then on: it did not get the port; the forbidden branch command was refused by its own check; 0 hook lines failed.
- Door killed twice under load: 26 events judged, 8 cut off while being judged (connection reset, which PreToolUse refuses); about 2,100 tries to take the port, 0 succeeded.
- Door AND service killed at one moment: the port is free. A stranger that takes it is believed until the next prompt: the forbidden call ran, the next prompt was refused.

**What remains.**
1. Both dead at one moment, as above.
2. One holder only, so its death frees the port: from a door's start until the service has its hold (at once if a service runs, otherwise from the service's own start); from a service's death until the next is up; and all the time while the service is switched off by its `off` file.
3. Windows only. On macOS and Linux every call is refused: the caller cannot be told, and there is no handover. Left as it is; still a blocker for one hooks file on all machines.

**Can a stranger cause it?** Nobody inside the threat model was found able to end both.
- A web page has its head read and gets 403. Another user's program reaches only the two ports. Floods of 1,024 half requests, oversized or malformed heads and 200 odd requests left both alive and answering (tests/door_dies.rs).
- No `panic = "abort"` in rust/Cargo.toml, so a fault in one request does not end the process.
- Another user who is not an administrator cannot end this user's processes by Windows' own rules: not tried with a second account.
- Not ruled out: using up the memory of the whole machine. A stranger could otherwise only wait for both to die by chance.
- A flood can make calls be refused, never let one pass.

**Options.**
- Door for everything (recommended): no program start per event, 8 per session start and 1 per prompt. Leaves the both-dead case and the short single-holder windows, Windows only.
- `kit-hook` for everything: a program start per event. Leaves no gap at the port, because it proves the service first.
- Mixed, `kit-hook` for PreToolUse and the door for the rest: a program start per checked tool call. Leaves the door's gap for Stop and the other events only. NOT written: it was to be written only if the shared socket failed.
No timing: the machine was busy.

**Conditions before the switch.**
- CLOSED: events at the door are authenticated (caller is a Claude Code process on record, of this user).
- CLOSED: caller accepted by program name alone; a taken port only warned about; a live door accepted on another port.
- CLOSED: session environment kept by broad prefixes.
- CLOSED: the token went to an unproved peer on a stale lease's port. `door::post` is the one function there that sends a token or leads to a socket, and it runs the token-free /health proof first. Test: `a_stranger_on_the_port_of_a_stale_lease_gets_no_token_and_gives_no_port`; its stale door lease names a process whose command line does hold `--door`, so `keep::runs` alone would have been fooled.
- NARROWED, for Chris: the fixed port proves its listener only at a session start and a prompt; within a turn it now takes the death of both.
- OPEN: macOS and Linux.
- OPEN: the published copy. Runtime 2c67e63a, published by another agent, knows `--door` but without the shared socket and the proof. A publish holding 00f0231e and 59a53abe comes before the steps under "Switch, once decided".

Tests on this code: door_dies 7, door 9, swap 11, codex 5, claude_http_trial 5 of 6 (the published-copy trial not run). On 00f0231e: service 10, claude 6, claude_wiring 3, scripts/publish-programs.test.mjs 27 (with another writer's uncommitted edits in it).

2026-12-30, addition to the shared-socket section, third commit '8c97fe84'. (1) A service that is leaving answered /health without proof, so the door never told it of a stopped call; it now proves itself with the status of leaving, and door::post asks for the proof alone. (2) Who sends a token: door::post (proof inside); client.rs ask_lease, whose two callers take only a lease that proved itself just before; self_check.rs, which posts to the port its own process listens on. Between proof and post there are two connections, so a peer that dies in between and is replaced at that instant is not caught. (3) Rerun on this code: door_dies 7, door 9, service 10, swap 11, codex 5, claude_http_trial 5 (published-copy trial not run), publish-programs 27. (4) The published copy is now b8aa89af; not checked whether it holds the shared socket.

2026-12-30, correction to the addition above: its commit is 85cecb0b. The published copy b8aa89af is built from a commit that holds 00f0231e, 59a53abe and 395e177b, and not 85cecb0b. So the condition 'published copy' is narrowed to: one more publish, for the leaving service's proof. The http lines are still in no hooks file, so the door is not started.

2026-12-30 07:15: shared listening socket works (00f0231e, 59a53abe, 85cecb0b): a stranger gets the port only when door and service die at the same moment, believed until the next prompt; no way found for anyone in the threat model to cause that. Recommendation to Chris is now: door for everything. Question after 9 AM. Loader agent goes on with publish-wiring.mjs, loaded.mjs, macOS/Linux caller identity.

2026-12-30, review of the builds port: a junction under incremental/ could lead a delete outside the checkout (kit-builds/src/stale_link.rs); outside Windows a stopped build leaves children running (worker.rs). Sent to the commands agent, the delete first.

cap and builds run in Rust and are live. cap: b8aa89af. builds: ff3d4959 with its safety fixes 9c346941; the live copy is 9c346941. Way back: npm run publish:back (goes to the copy left last). Both publishes carried the loader agent's hook-service commits.

A first builds publish (ff3d4959) was cancelled before it went live, after the commit review: the stale-link recovery could delete through a linked incremental folder. Every folder delete now goes through kit-base guarded_delete (refuses any reparse point below the checked folder, re-checked right before each delete); no crate named clears nothing. A stopped run ends its whole tree (own process group outside Windows) and its build folders stay taken until that tree is gone. The JavaScript (scripts/broker/incremental.mjs, detached-run.mjs) has both faults still; it runs only for callers that import it.
Run on Linux (WSL): the kit-base tests of the delete and of the tree stop, 4 passed. NOT run on Unix: kit-builds as a whole (SQLite needs a C compiler for that target here), so builds --run itself is unproven there.

To the loader agent (a45fb3a18c2af6ce1): builds --wait is mine and is done; bin/builds --wait uses kit-broker's build_write_hold, not hooks/lib/build-write-hold.mjs. scripts/broker/build-wait.mjs is no longer reached through bin/builds.

Measured, median of 5 (processes, ms, machine busy): run 12, 913, 28% -> 7, 309, 31%; result 8, 381, 13% -> 2, 40, 38%; wait on a free file 4, 520, 26% -> 2, 57, 39%; ended 8, 471, 13% -> 9, 186, 42% (git per checkout); broken 4, 222, 18% -> 2, 39, 35%; help 4, 217, 12% -> 2, 39, 28%; readout 6, 1053, 20% -> 2, 56, 29%. cap bug 2, 2042, 35% -> 2, 455, 51%; cap note 2, 2123, 42% -> 2, 481, 52%.

Proof: 11 command lines gave the same output, error text, exit code and output file from both programs, and each read the other's run records; --help, --broken, --ended, --result, refusals byte-equal. Tests: kit-builds 20, kit-api runs 6, waits 4, launchers 2, supporting crates' named tests passed.

Deliberate differences: a wrong --cancel or --result without an id says a run id is required; a stale link with a link in the way, or no crate named, is not retried; bash is assumed to know pipefail on Windows without a probe.
Still Node inside builds: a git push inside a run starts scripts/broker/push-gate.mjs.

Hook service side, what was still JavaScript. (1) hook-service --wiring <tree> (hook-service/src/published_wiring.rs) prints what scripts/publish-wiring.mjs says; compared case by case with the script on today's hooks.json, claude-http.json and claude.json, whole and with faults (tests/published_wiring.rs, 5 passed). Only the words of the JSON reader after 'cannot be read' differ. runtime-publish.mjs still calls the script: its tests publish stand-in programs that are text files. (2) kit-hook loaded (src/loaded.rs) equals hooks/service-module/loaded.mjs in words and files left (tests/loaded.rs 1, lib loaded:: 4 passed). hooks.json not changed: once a published copy holds this kit-hook, the line is command '${CLAUDE_PLUGIN_DATA}/../../../claude-kit-runtime/current/bin/kit-hook' with args [loaded]; the door wiring needs no such line. (3) builds --wait landed in Rust by the commands agent (ff3d4959), left alone. (4) door/program: Linux by /proc ran for real in WSL (10 passed; as another user it answers none); macOS by libproc only type-checked, its structure offsets tested on made-up bytes, never run on a Mac. The whole hook service was never built for either system (bundled SQLite needs a C compiler for the target). Port handover, the service's hold on the port and the door-process check stay Windows only. Claude Code is also known by its installer's folder claude/versions.

2026-12-30 08:30: loader round 4: wiring check and session-start guard in Rust with parity (not called live yet), caller identity on Linux run in WSL, macOS never run (ca6dfe3c, 5972f281, 99b1fa90, fd11d9b0). List of JavaScript left on that side is in the agent's hand-back: the hooks module (goes with the door), gate-wiring.test.mjs, the publisher with 13 scripts and 8 tests. Publisher port started; no live publish with it without its own check.

q fts is answered in Rust since b7603d38, with a fix in 1b47ffb4, both published. 95 real command lines gave the same output, error text and exit code in both programs. Now 6 processes, none of them Node, and 304 ms (median of 5, machine 67 % busy); the JavaScript took 571 ms (68 % busy). FAULT OF MINE, live for about 10 minutes between the two publishes: started from the runtime's link 'current', the program took the .ai snapshot in the published copy for a second kit store, so each q fts read thousands of items anew and took 2 to 16 s. Cause: is_sealed_runtime knew a published copy by its commit name only. Now it knows the link too; kit-store tests/fill.rs shows a second fill reads nothing. t and cap filled the database through the same function and are cured with it. Lesson for each later port: time the published program itself before leaving it live, not only the build in target/. Still to Node: q fts of a root the registry does not know, --no-db, and an option it lacks (files a gap). Way back: npm run publish:back.

2026-12-30 06:00: automated commit review, two points in rust/crates/kit-gates: network paths from a prompt touched before the local check (src/place.rs), guessable temp folder for the dry-run transcript (src/agent.rs). Sent to agent afb30a54daf44ab07 with a search for the same shapes in the other crates.

The publisher is in Rust: crate kit-publish, run as 'kit publish', landed df93db9b (link and command-line reader moved to kit-base), 85361745 (the publisher), 45932c21 (launcher scripts/publish-runtime, npm scripts go through it). The npm scripts still run scripts/runtime-publish.mjs; CLAUDE_KIT_PUBLISH=rust runs the published 'kit publish' and refuses while the published kit holds none. No live publish was made with it. Tests: kit-publish tests publish 7, prune 6, lock 3, followup 1, wiring 4, lib 3; beside_the_script runs both publishers through the same 26 steps and compares output, exit code, every file and link, and the words given to cargo; kit-api publish_launcher 1 runs the four npm scripts through cmd and sh. Differences on purpose, all keep more: a copy a program was started from through a link, a copy with an open file, and every copy while the registry or the processes cannot be read. Way in: one ordinary publish installs the program; then a publish of a later commit with CLAUDE_KIT_PUBLISH=rust and --keep above the number of copies, so nothing is deleted; read back current, previous, the file list and the service; undo with npm run publish:back without the variable. The .mjs files stay until that was read back; then the default in scripts/publish-runtime(.cmd) flips, and the marker in hook-housekeeping/src/session.rs (scripts/runtime-publish.mjs exists) has to name another file before that script goes.

Handoff, 2026-12-30, commands agent (brief items 2 and 3).

Runs in Rust and starts no Node (published): `t` notes, edit, session, uat, note, epic, request, question, new, status, tick, untick, criterion, link, unlink, files, comment, ack; `cap`; `builds` (--run, --result, --wait, --ended, --broken, readout); the cargo shim's own part; `q` code, sym, file, lines, show, fts; `q gates <gate>` and its dry runs --draft, --check and --check-text (b26aac20), several drafts in one call.

Processes and median time, before then after (machine busy 12 to 47 % unless said):
- t notes 6, 1613 ms; 2, 440 ms. t session 6, 1384; 2, 387. t comment 6, 4529; 2, 477. t note 6, 2401; 2, 823.
- cap bug 2, 2042; 2, 455. cap note 2, 2123; 2, 481.
- builds --run 12, 913; 7, 309. --result 8, 381; 2, 40. --wait 4, 520; 2, 57. --ended 8, 471; 9, 186. --broken 4, 222; 2, 39. readout 6, 1053; 2, 56.
- cargo --version by the shim 6, 281 to 572; 6, 123 (none of them Node now).
- q show 4, 69; 2, 48. q code 8, 302; 6, 392 (80 % busy). q fts 6, 571 (68 %); 6, 304 (67 %).
- q gates reply --draft 20, 1110 (29 to 35 %); 2, 454 (23 to 27 %). agent 18, 1292; 2, 454. question 17, 730 (40 to 44 %); 2, 675 (24 to 26 %). Three reply drafts in one call: 479.

Still starts Node, with the ticket's calls in 5 days: `t` decide 639, and its verbs revise, triage, sign, asked, ask, resolve, config, red-by-design, move, receipt, and edit of a decision's body; gate-strictness 464; asked 194; claims 61; code-graph, deck-deploy, duplicates, land-patch, move-lines, rem and restore-tree (calls not counted); `q` recent and the other verbs not named above, and q fts with --no-db, --topic, --help, an unknown --root or an option it lacks; a git push inside `builds --run` (scripts/broker/push-gate.mjs); builds of every project not set to "rust" in ~/.claude/claude-kit-build-budget.json (only marblequest is); cargo-nextest and cargo-ndk; the daily code index sweep; the live filing of check faults and process failures (kit_t::filing::file can do it now: check_fault.rs file_tickets and hook-reply-rules filing.rs are the callers to move).

Item 2, the service as the API, is NOT built. The commands are written for it: kit_store::command takes Call{args, cwd, env, kit_root, now_ms, early} and gives Answer{stdout, stderr, code}, with no print, exit or process folder inside t and cap. Each now runs in the small Rust program itself. Next step there: one module in hook-service and one route line in server.rs before event::answer_then; send only when the lease's kit root is the client's own; a call accepted and then lost is reported, never run twice; `builds --run` stays in the client. No route line exists yet, so the loader agent has nothing of mine in its files.

Next step in the port: `t decide` with its duplicate, restate and terms checks, then revise and triage.

Deliberate differences from the JavaScript: q gates judges the session of the caller (CLAUDE_CODE_SESSION_ID) before the newest transcript; it leaves the triage line out; a check that failed is said to have judged nothing; JSON errors are worded by serde. `t` archives old session entries, finds an id by file name first, and says on stderr when a verb is still JavaScript. `builds` says a missing id for --cancel and --result. q fts names a store file it could not read.

Proof of the dry runs: 145 real drafts of marblequest judged by both programs, every verdict and exit code equal. In 7 the text differed: 6 are wordings and one note that the live Rust checks have and the old JavaScript copies lack, 1 is one more word in an advisory list of terms (cause not checked). No .mjs was deleted: the old modules are still imported by the tests and hooks/legacy.

Review of 2026-12-30, two findings in kit-gates, both real, fixed in 4086fd13: a path in a prompt was opened before it was known to be local; the stand-in transcript lay in a known temp folder. One check now, kit_store dispatch_target::is_openable. The same shapes elsewhere: the dispatch guard's worktree search let `/\host\share` through (fixed); the id folder of `t` and the transcript measures' cache followed a planted folder (fixed). Left for their owners: hook-commit-gate embeds.rs `kept_in` (temp/claude-kit-embeds) and kit-publish followup.rs `failed_of` (temp/kit-publish-<process id>, create_dir_all). The JavaScript id-reserve.mjs still follows a planted folder until `t decide` is ported. kit-q rev.rs is safe: create_dir refuses a name that is there.

Way back from a publish: `npm run publish:back`.

Publisher, later the same day: 06453d9d adds a hook-service test (swap, a_step_back_of_the_publisher_hands_over_and_the_service_it_started_stays) that moves current three times through 'kit publish --back' with a built service; the last service still judges after the publisher ended. Copies of the real runtime folder: two runs (rust/target/publish-real.txt with nothing deleted, 30265 entries alike; publish-real-2.txt with --keep 2, the two oldest copies deleted by both, 18934 entries alike), every step alike. Both runs then ended red on the test's own last check, that the real folder had not changed: ordinary publishes by another agent ran meanwhile (b26aac20, 4086fd13, 32515008). No finished copy was gone. The check now looks at finished copies only; the run of that is run-20261230122109-e71f, output rust/target/publish-real-3.txt, read with builds --result. The launcher is in live use on its default route since 4086fd13. The published copy 32515008 already holds kit publish, so the first live Rust publish needs no publish before it. Left alone and untested: 17 .staging-* folders of dead publishes in the real runtime folder, which neither publisher sweeps.

Addition to the handoff: 32515008 is live; timed while other agents built: q gates reply 2 processes, 596 ms (56 % busy); q fts 6, 860 ms (57 %); builds --ended 9, 325 ms (82 %); t --help 2, 48 ms (66 %). 01931577 adds a test of a brief judged with no session on the machine. The search for the two shapes covered drive-letter patterns and temp_dir uses only. One more place for its owner: hook-sync-data replay.rs puts a git index at a guessable name in the temp folder. kit-store turn_state.rs checks its folder for a link and an owner before use.

2026-12-30: for the questionnaire after 9 AM: only marblequest's builds use the Rust runner; agent recommends all projects (~/.claude/claude-kit-build-budget.json). Agent afb30a54daf44ab07 goes on with the service API, then gate-strictness and t decide.

run-20261230122109-e71f ended green (rust/target/publish-real-3.txt): on copies of the real runtime folder a publish that deletes the two oldest copies, a step back and a step forward are alike by both publishers, 18979 entries, and the real folder is unchanged.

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
