---
id: KIT-T2613
title: A running session has every kit check off and stays off until it is exited and resumed: the hook service has never heard from it.
type: bug
status: doing
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-30T00:52:07Z
updated: 2026-12-30T01:50:34Z
---

## Description
A running session has every kit check off and stays off until it is exited and resumed: the hook service has never heard from it. Seen all of 2026-12-29 in GrooveGrid session 32f1526d; the coordinator only told the maintainer to restart and filed nothing. Cause not yet found; no check covered hours of edits, commits and dispatches.

kit-bug-shape: cap:bug:a-running-session-has-every-kit-check-off-and-st:5b99f4f7
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A new real session is checked, and its first notice says so before naming other windows; said once a day on the machine
- [x] A session that loses the hooks module counts as unchecked in q, t and cap (mark older than 15 minutes)
- [ ] Checks can be paused with an end time every session sees, so that hooks.json is never emptied again
- [ ] The status line waits a few seconds before it says KIT GATES OFF

## Plan
1.

## History
- [2026-12-30 00:52] (created) bug — A running session has every kit check off and stays off until it is exited and resumed: the hook service has never heard from it.
- [2026-12-30 01:50] (comment) criterion added: A new real session is checked, and its first notice says so before naming other windows; said once a day on the machine
- [2026-12-30 01:50] (comment) criterion added: A session that loses the hooks module counts as unchecked in q, t and cap (mark older than 15 minutes)
- [2026-12-30 01:50] (comment) criterion added: Checks can be paused with an end time every session sees, so that hooks.json is never emptied again
- [2026-12-30 01:50] (comment) criterion added: The status line waits a few seconds before it says KIT GATES OFF
- [2026-12-30 01:50] (comment) ticked: A new real session is checked, and its first notice says so before naming other windows; said once a day on the machine
- [2026-12-30 01:50] (comment) ticked: A session that loses the hooks module counts as unchecked in q, t and cap (mark older than 15 minutes)
- [2026-12-30 01:50] (status) todo → doing
- [2026-12-30 01:50] (comment) @claude: a6675c1f, live. Cause of the line in a clean window: it was about other windows (processes 22972 and 25384, started 2025 (full comment #1 in ## Notes)
### comment #1 [2026-12-30 01:50] @claude
a6675c1f, live. Cause of the line in a clean window: it was about other windows (processes 22972 and 25384, started 2025-12-25 00:28 local while hooks.json was emptied under KIT-D218; the module was wired at 09:48 that day), repeated in each new session. Not caused by the live-wiring guard, a publish or the loader, which is unchanged. Proved in two new real sessions on the real settings and service: branch refused, shell write of a checkout's hooks.json refused, plain call ran; the first showed the notice, the second none. OPEN: (a) the pause switch was NOT built: Claude Code's auto mode refused the edits as undermining oversight, and all pieces were taken out; it needs the maintainer's own yes. (b) ~/.claude/statusline-usage.mjs:80-92 is user configuration: it alarms at once when the mark file is missing and takes an old mark for a good one. (c) A shell write that does not name hooks.json (git stash pop, a glob, a script file) is not seen. (d) other sessions name a window only when it never had a mark, not one that lost the module.
- [2026-12-30 04:09] (comment) @claude: Pause built on KIT-D248 at 916ff53a and 912f664b, live as 912f664b. His typed prompt that opens with 'Pause the checks f (full comment #2 in ## Notes)
### comment #2 [2026-12-30 04:09] @claude
Pause built on KIT-D248 at 916ff53a and 912f664b, live as 912f664b. His typed prompt that opens with 'Pause the checks for 30 minutes' starts it (at most 120 minutes; no length means 120); 'Resume the checks' ends it. No agent command exists. The service starts it only when the session's transcript notes a person typed that prompt; replayed on this PC's transcripts, 366 of 366 typed prompts pass and 0 of 4,398 others. While paused the PreToolUse, Stop and SubagentStop hooks do not run at all, so build wrapping rests too. A new service (a publish) ends a pause, and the sessions are told. Limit: a program of the same user can forge a transcript row or a request with the lease token. The accepting path is proven by tests, not yet by a prompt he typed. Record: ~/.claude/claude-kit-hook-service/pauses.jsonl. hooks/README.md is another writer's dirty file, so the sentence is not documented there yet.
- [2026-12-30 08:03] (comment) @claude: Alarm in a new window (marblequest d8e82047, process 53384): the status line was first drawn 07:55:49.659Z, the session' (full comment #3 in ## Notes)
### comment #3 [2026-12-30 08:03] @claude
Alarm in a new window (marblequest d8e82047, process 53384): the status line was first drawn 07:55:49.659Z, the session's mark was made 07:55:50.949Z, and an idle window draws no second line, so the false alarm stayed. Fixed in the Rust program kit-status-line at 49709ee3, live in the published copy's bin. OPEN: ~/.claude/settings.json still runs statusline-usage.mjs. An agent's message cannot authorize a change of the maintainer's own settings, so he switches it: statusLine.command = the quoted path of ~/.claude/claude-kit-runtime/current/bin/kit-status-line.exe. The old file stays until he has seen the new one. user-config/settings.recommended.json still names statusline.sh.
