---
id: KIT-T2246
title: Session start switches on a submodule's own git hooks without checking the submodule is the real framework
type: bug
status: review
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T07:46:29Z
updated: 2026-12-24T08:25:16Z
---

## Description
Finding of the automated security review of commit 12491376 (KIT-T2230), confirmed by reading the code 2026-12-24.

hooks/lib/framework-pin/hook-wiring.mjs: hookWiringLine calls wirePushHook(subDir) when isSubmoduleOf(root, subPath) is true. isSubmoduleOf (hooks/lib/framework-drift/discover.mjs) proves only that the folder is a real submodule of the opened project. Nothing checks that the submodule is the framework. wirePushHook's own header says the caller vouches that the tracked hooks are trusted to run; this caller does not.

Effect: opening a session in a cloned project whose submodule folder is named like the framework sets core.hooksPath to that submodule's tracked `.githooks`. Every hook in that folder then runs on later git commands there, not only pre-push. On this machine the projects are Chris's own; the kit repo is public.

Expected: the wiring happens only when the submodule's actual origin URL equals the framework's trusted URL, held in the kit's own framework definition or the machine registry, never in the opened project. On any other origin, or when it cannot be read, the step only reports and prints the wiring command, as it did before 12491376. A real framework submodule is still wired.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A submodule's hooks are switched on only for a listed framework checkout with matching origin, HEAD on its main and an unchanged hooks folder; an unverified one gets no wiring command (framework-pin-hooks 40 passed, framework-pin 29, upstream-gate-pre-push 25)

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2230, KIT-T1300
### comment #1 [2026-12-24 07:56] @claude
Exposure checked 2026-12-24 01:55: every rapid-game submodule under D:/dev points at Chris's own CSparks/rapid-game, so nothing foreign is switched on here. The hole matters for a cloned outside project. The fix is uncommitted in the checkout (trusted-origin.mjs); publish the runtime when it lands.

Fix: hooks/lib/framework-pin/trusted-origin.mjs; wiring runs only when the submodule's stored origin equals the origin of the checkout the machine registry records under the framework's name, read with --local --no-includes, exactly one value. A registered checkout inside the opened project is not read, so the project holding it is report-only. ssh and https forms are treated as different. Tests: framework-pin-hooks 27 passed (10 passed 17 failed before), upstream-gate-pre-push 25 passed, framework-pin passed. Not covered: the check proves the origin URL, not that the checked-out commit is on the origin's main.
### comment #2 [2026-12-24 08:08] @claude
Review of 5dc659f6 found the trust anchor too weak: registry.projects is written from repo content (coordinator's brief chose it), the checked-out commit was not checked, and an untrusted submodule was still told how to wire. Now required: the framework checkout listed in trustedScripts, matching origin, HEAD on the framework's main with a clean .githooks; no command otherwise. For Chris after 9 AM, by questionnaire: whether to list D:/dev/road-generator/rapid-game as trusted, which turns the automatic wiring on for new checkouts.

Tightened after review of 5dc659f6: wiring now needs (1) the registered framework checkout listed by the maintainer (registry-set.mjs trust-scripts), since recordProject writes registry.projects from repo content, (2) matching origins, (3) the submodule HEAD on that checkout's origin/main and its hooks folder unchanged, ignored and overlooked files included. An unverified submodule gets no wiring command. The trust list is empty on this machine, so the step only reports until the checkout is listed. Tests: framework-pin-hooks 40 passed (13 passed 27 failed before), framework-pin 29 passed, upstream-gate-pre-push 25 passed. Time of check and wire in the temp fixture: 1831 ms at 93 percent CPU with a build running; 4577 ms in an earlier run whose load was not checked. Census: 8 registered projects carry the submodule, core.hooksPath set on 5, none with a non-matching origin; stiletto-2349 points at the kit's own .githooks by absolute path. Limit: verified at the moment of wiring only; a later checkout of the submodule keeps the wiring.
### comment #3 [2026-12-24 08:25] @claude
Review of ebee5318, two findings, no change made. (1) Files the hooks call outside .githooks are not compared with HEAD: true, but reaching it needs a commit of the private framework repo, its origin, and a checkout Chris listed (the list is empty); requiring a wholly clean submodule would refuse every checkout with work in progress. (2) The push gate still prints the wiring command for an unwired repo: pre-existing (KIT-T1300), a message on a push someone started, nothing is switched on. Reopen (1) if the framework repo becomes public.

## History
- [2026-12-24 07:46] (created) bug — Session start switches on a submodule's own git hooks without checking the submodule is the real framework
- [2026-12-24 07:56] (comment) @claude: Exposure checked 2026-12-24 01:55: every rapid-game submodule under D:/dev points at Chris's own CSparks/rapid-game, so  (full comment #1 in ## Notes)
- [2026-12-24 08:06] (landed) 5dc659f6 Session start wires a submodule's pre-push gate only for the framework's own origin (implements KIT-T2246)
- [2026-12-24 08:08] (landed) 33b25e75 Ticket: the landing line of the origin check (implements KIT-T2246)
- [2026-12-24 08:08] (comment) @claude: Review of 5dc659f6 found the trust anchor too weak: registry.projects is written from repo content (coordinator's brief  (full comment #2 in ## Notes)
- [2026-12-24 08:23] (landed) ebee5318 A submodule's hooks are switched on only when verified as the listed framework's (implements KIT-T2246)
- [2026-12-24 08:23] (landed) 07575d51 Ticket: the landing line of the verified-framework check (implements KIT-T2246)
- [2026-12-24 08:24] (comment) criterion added: A submodule's hooks are switched on only for a listed framework checkout with matching origin, HEAD on its main and an unchanged hooks folder; an unverified one gets no wiring command (framework-pin-hooks 40 passed, framework-pin 29, upstream-gate-pre-push 25)
- [2026-12-24 08:25] (comment) ticked: A submodule's hooks are switched on only for a listed framework checkout with matching origin, HEAD on its main and an unchanged hooks folder; an unverified one gets no wiring command (framework-pin-hooks 40 passed, framework-pin 29, upstream-gate-pre-push 25)
- [2026-12-24 08:25] (comment) @claude: Review of ebee5318, two findings, no change made. (1) Files the hooks call outside .githooks are not compared with HEAD: (full comment #3 in ## Notes)
- [2026-12-24 08:25] (comment) @claude: (fixed) ebee5318, live in runtime ebee5318
- [2026-12-24 08:25] (status) todo → review
