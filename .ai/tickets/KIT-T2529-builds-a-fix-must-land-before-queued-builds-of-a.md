---
id: KIT-T2529
title: builds: a fix must land before queued builds of a broken crate.
type: feature
status: todo
priority: medium
milestone:
labels: [kit-feature]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T02:12:45Z
updated: 2026-12-29T02:12:45Z
---

## Description
builds: a fix must land before queued builds of a broken crate. 2026-12-29 02:10Z marblequest: edits fixing the 5 compile errors (floor/figures.rs, render/edges.rs) waited for running builds while the queue started the next doomed build at once; four builds in a row failed on the same errors, and the fixes were starved up to 4 min each. Wanted: when the crate is marked broken, waiting edits go before the next queued build, queued builds of that crate hold until an edit lands in it, and builds --cancel <run id> ends a run of one's own (there is no cancel today).

kit-bug-shape: cap:feature:builds-a-fix-must-land-before-queued-builds-of-a:a38a06d2
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Published ec27c463 (commits b2a80248, ec27c463). builds --cancel <run id>: live; checked live with a ping run (cancelled after 11 s). Waiting-edits-first and hold-builds-of-a-broken-crate: built and tested behind the budget-file switch edits_first, OFF, because it goes beyond KIT-D236 (Chris: only edits already under way hold a build) and KIT-D238 (one named file, once, 90 s); turning it on needs his answer. Gap seen, not fixed: the broken-crate marker is written by the hook after the failing build call returns, so the next queued build of that crate can start before the mark exists. Not covered: the Node runner reads the new ticket field but does not stand aside itself.

03a04a9c closes the mark-timing gap listed as open above: the runner notes a failed compile before it lets go of the sources. The switch edits_first stays off.

ANALYSIS (discussion with Chris, nothing approved): the "waiting edits go first" switch for MarbleQuest. The switch is off; no setting or code changed for this note. Times are UTC on 2026-12-29 (local is 6 h behind).

A. What goes beyond which ruling
The switch was built on the coordinator's task, not on a ruling. Item by item:
1. A queued build steps aside once for edits already waiting, including edits begun after the build asked. Beyond KIT-D236 ("an edit that begins after the build asked never pushes it back").
2. While the crate is broken, every waiting edit of it goes first, again and again. Beyond KIT-D238, which allows one turn per break, only for the file the error names, and says KIT-D236 stands in every other case.
3. While broken, queued builds hold until some .rs or Cargo.toml is written, at most 90 s. Beyond both: a build is held with no writer waiting at all.
4. Time spent standing aside is booked as edit wait and does not count toward the build's own 280 s give-up, so a build can outlive the 170 s its caller has. No ruling names this; it cuts against the reason given for KIT-D236.
Inside the rulings: KIT-D240 holds (nothing is written while a build compiles) and a running build is never stopped.

Narrower form: a declared batch. A writer says "these files are one change" and says when it is done; builds that asked AFTER it began wait for the last file, up to a cap; builds that asked before are never pushed back. Whether this is inside KIT-D236 depends on reading "already under way" to cover files of the batch not yet sent. That is my reading, not settled; it needs his yes. A hold scoped to one assistant message needs no declaration but ends if the message is cut, as happened tonight. Neither exists in code.

B. Replay of tonight
MEASURED (build log, builds ending 03:04-03:19, the three kit versions that ran then: 49e7ddec, 16994307, ec27c463): 27 builds, 19 failed: 17 at compile, 2 in the test run. The coordinator's 20 of 33 is a different count; its window and method are not checked.
The 17 compile failures by cause:
- 4 ending 03:07:18-03:08:50: other writers' inconsistent changes (unresolved imports, private items, argument counts under assets/floor and walls). Not traced further. No rule here is known to help.
- 7 ending 03:10:41-03:15:24: one writer's half-landed change (routes, then ways, ROAD_ROOM_M, barrier). All 7 builds asked after that change's first edit (03:08:51). Its 31 edits were one message sent 03:08:51-03:09:55; builds compiled it part-landed; the edits waited; at about 03:13 a message arrived and the last 6 calls were cancelled; 10 edits (those 6 plus 4 new) were resent 03:13:19-03:13:32.
- 6 ending 03:15:56-03:18:03: one real error (a closure borrowing n, ways/census.rs:172). The fix was sent at 03:16:20 and waited 103 s while three builds queued before it each compiled the broken file.
KIT-D238 and the 6: it is exactly its case and it did not act. Cause not proven. Known: at that time the Rust runner did not note a failed check or build (fixed in 54a2a2e3, live after the window), and the first census failures were cargo check. Other candidates: the broken mark still named an earlier error's file, or the break's one turn was spent.

Estimated compile failures out of those 17 (by cause, judgement, not a simulation):
- Code that ran then (measured): 17.
- Today's code, switch off (f55eaa56): 14 to 17. The fix turn should now save the 3 builds that compiled after the fix was sent (ending 17:23, 17:46, 18:03). Not proven by a live case.
- With the switch: about 12 to 17. On the census error it does what KIT-D238 already does. On the half change it mostly does nothing: calls of one message arrive one at a time, so when one lands no other edit is waiting and the next build starts.
- With a declared batch: 7 to 17. 7 if the declared change compiles when declared done and the fix turn works; the writer's files all landed by 03:15:28 and no half-change error appeared after that. 17 if neither holds. A hold of one message only: unknown, because 4 of the later edits were not in it.

Waits (measured): 12 of the 27 builds took over 170 s from asking to result; the longest 538 s. 18 edits that had to wait and then landed waited 5 to 205 s, middle value about 87 s; 6 more were refused for a file another writer held and 6 calls were cancelled by the incoming message.
Waits under the alternatives (estimates, weak):
- Switch: a waiting edit would wait at most the rest of the running compile (compiles here ran up to 120 s) instead of the queue; builds wait correspondingly longer, and by rule that time does not count toward their give-up. No number per build.
- Declared batch: the four builds asked 03:09:09-03:09:16 would have started when the change finished, about 03:09:55 at the writer's sending pace (about 40-46 s wait, against 46-148 s measured), and the writer's own edits would hardly wait at all. A slower writer costs each held build up to the cap.
- Builds over 170 s: not predictable for any variant. Cap plus compile is what matters: with compiles of up to 120 s, a cap above about 50 s can push a full library test past 170 s.
A queue simulation I wrote was discarded: it deadlocked on the census fix and did not reproduce the measured edit waits, so none of its figures are used.

C. Recommendation, in plain words for Chris
"Keep the switch off. It lets edits jump ahead of builds more often than you allowed, and tonight it would not have fixed the main problem: builds starting on a change that was only half written. What would help is letting an agent say 'these files are one change', and having builds asked after that wait until it is finished, for at most 60 seconds. You said a build waits only for edits already under way, so counting the whole change as under way is something only you can confirm. Worst case: an agent announces a change and then hangs or gets interrupted; every build asked after it loses up to 60 seconds, then runs anyway and may fail on the half change, and a long test build may then take longer than the 3 minutes its agent can wait."
Costs nothing and needs no ruling: brief writers to add definitions before their uses (new file, then its mod line; constant, then the reader), so each step compiles.

Correction to the edits-first analysis: refusals for a file another writer held in tonight's window were 7 (six on dungeon.rs, one on mount.rs at 03:15:26), not 6.

## History
- [2026-12-29 02:12] (created) feature — builds: a fix must land before queued builds of a broken crate.
- [2026-12-29 03:01] (landed) b2a80248 A session ends its own build runs with builds --cancel (implements KIT-T2529)
- [2026-12-29 03:06] (landed) ec27c463 A switch lets waiting edits and the fix of a broken crate go before queued builds (implements KIT-T2529)
- [2026-12-29 03:14] (landed) 03a04a9c A fix that landed before the broken mark was written counts (implements KIT-T2529)
