---
id: KIT-T2455
title: A subagent edited repo source with a python heredoc from Bash (five rg-music files, RG-T482) although the standing rule says source is…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T19:13:22Z
updated: 2026-12-27T19:13:22Z
---

## Description
A subagent edited repo source with a python heredoc from Bash (five rg-music files, RG-T482) although the standing rule says source is edited only with Edit and Write; no gate refused it. Root cause: the shell-write gate does not see an inline python -I - heredoc that opens repo paths for writing, and a session message that allows shell edits was followed over the standing rule. Prevention: refuse a python or node inline script whose text opens a tracked path for writing.

kit-bug-shape: cap:bug:a-subagent-edited-repo-source-with-a-python-here:979aaf60
first seen in rapid-game. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] The after-run detector names a python heredoc that rewrites tracked source, and one that rewrites untracked source (rust/crates/hook-hand-write-detect/tests/heredoc.rs).
- [x] A session in which no kit hook runs is told so.
- [ ] The Claude processes started before 2026-12-25 09:48 are restarted (maintainer action).
- [x] The user is told by the sessions that do run hooks, and the unserved session by every q, t and cap it runs (tests/gates_off.rs, hooks/unserved-session.test.mjs).

## Plan
1. Restart the old processes. 2. Give a session without hooks a notice from something it still runs.

## Notes
The stated root cause is wrong. No trace shows a kit hook running in the session of both incidents (32f1526d, claude.exe 22972, started 2026-12-25 00:29; the hook wiring changed later that day): nine claude.exe processes run and the service log holds rows for two sessions, none for it; its transcripts hold no hook refusal, the state folder has no file for it, and shell reads of kit source went unrefused. A temporary hooks/compat-run.mjs, the entry of the old wiring, was not called either, so restoring that file would change nothing. Other plugins' command hooks do run in that session; no hook record in any of its transcripts is the kit's, and no KIT GATES OFF notice from hooks/service-module/loaded.mjs appears, including at a /clear on 2026-12-26. Whether loaded.mjs did not run or ran silently is not known. Why that process runs no kit hook is not proven: the probe of hooks.json was refused by Claude Code's auto mode and was not retried another way.
The detector itself names both incident shapes (the recorded formant command against a fixture repo, and heredoc.rs). The proposed refusal of inline script text before the run is not built: KIT-D219 rules that a shell command is not read to find what it writes.
The "session message that allows shell edits" is Claude Code's auto mode notice; the standing rule outranks it.
Same cause: KIT-T2451. KIT-T1335's restart notice is itself a hook, so it cannot speak in such a session.

Proven: t run from the unserved session 32f1526d printed KIT GATES OFF on stderr. Not proven: that the user-facing line shows in a live window (tested only as the hook's answer), and why the two processes run no kit hook (22972, 25384). Not covered: a service that dies after it marked a session; a session that runs no kit command, which only the other sessions report.

The status line script of the maintainer (~/.claude/statusline-usage.mjs, original kept beside it as .before-gates-off) starts with KIT GATES OFF in a session the hook service never heard from, excluded folders left out. He approved it by questionnaire: Add the marker. The file is outside this repo.

## History
- [2026-12-27 19:13] (created) bug — A subagent edited repo source with a python heredoc from Bash (five rg-music files, RG-T482) although the standing rule says source is…
- [2026-12-28 02:13] (comment) criterion added: The user is told by the sessions that do run hooks, and the unserved session by every q, t and cap it runs (tests/gates_off.rs, hooks/unserved-session.test.mjs).
- [2026-12-28 02:14] (comment) ticked: A session in which no kit hook runs is told so.
- [2026-12-28 02:14] (comment) ticked: The user is told by the sessions that do run hooks, and the unserved session by every q, t and cap it runs (tests/gates_off.rs, hooks/unserved-session.test.mjs).
