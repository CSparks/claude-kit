---
id: KIT-T2246
title: Session start switches on a submodule's own git hooks without checking the submodule is the real framework
type: bug
status: todo
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T07:46:29Z
updated: 2026-12-24T07:46:29Z
---

## Description
Finding of the automated security review of commit 12491376 (KIT-T2230), confirmed by reading the code 2026-12-24.

hooks/lib/framework-pin/hook-wiring.mjs: hookWiringLine calls wirePushHook(subDir) when isSubmoduleOf(root, subPath) is true. isSubmoduleOf (hooks/lib/framework-drift/discover.mjs) proves only that the folder is a real submodule of the opened project. Nothing checks that the submodule is the framework. wirePushHook's own header says the caller vouches that the tracked hooks are trusted to run; this caller does not.

Effect: opening a session in a cloned project whose submodule folder is named like the framework sets core.hooksPath to that submodule's tracked `.githooks`. Every hook in that folder then runs on later git commands there, not only pre-push. On this machine the projects are Chris's own; the kit repo is public.

Expected: the wiring happens only when the submodule's actual origin URL equals the framework's trusted URL, held in the kit's own framework definition or the machine registry, never in the opened project. On any other origin, or when it cannot be read, the step only reports and prints the wiring command, as it did before 12491376. A real framework submodule is still wired.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T2230, KIT-T1300
### comment #1 [2026-12-24 07:56] @claude
Exposure checked 2026-12-24 01:55: every rapid-game submodule under D:/dev points at Chris's own CSparks/rapid-game, so nothing foreign is switched on here. The hole matters for a cloned outside project. The fix is uncommitted in the checkout (trusted-origin.mjs); publish the runtime when it lands.

Fix: hooks/lib/framework-pin/trusted-origin.mjs; wiring runs only when the submodule's stored origin equals the origin of the checkout the machine registry records under the framework's name, read with --local --no-includes, exactly one value. A registered checkout inside the opened project is not read, so the project holding it is report-only. ssh and https forms are treated as different. Tests: framework-pin-hooks 27 passed (10 passed 17 failed before), upstream-gate-pre-push 25 passed, framework-pin passed. Not covered: the check proves the origin URL, not that the checked-out commit is on the origin's main.

## History
- [2026-12-24 07:46] (created) bug — Session start switches on a submodule's own git hooks without checking the submodule is the real framework
- [2026-12-24 07:56] (comment) @claude: Exposure checked 2026-12-24 01:55: every rapid-game submodule under D:/dev points at Chris's own CSparks/rapid-game, so  (full comment #1 in ## Notes)
- [2026-12-24 08:06] (landed) 5dc659f6 Session start wires a submodule's pre-push gate only for the framework's own origin (implements KIT-T2246)
