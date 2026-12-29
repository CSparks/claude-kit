---
id: KIT-T2566
title: A one-line edit by one agent locks the file against every other writer until that agent's run ends (up to 2 h), and the agent cannot…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T12:11:40Z
updated: 2026-12-29T12:11:40Z
---

## Description
A one-line edit by one agent locks the file against every other writer until that agent's run ends (up to 2 h), and the agent cannot release it. 2026-12-29 12:07Z, marblequest src/world/dungeon.rs: a55126b4 landed one line in the middle of a4db8605's structural change; every later edit of a4db8605 to that file was refused, the crate stayed broken for all writers (4 builds failed in 4 minutes), and a55126b4 had to end its run to free it. Root cause: the per-file claim (hooks/lib/checkout-holder.mjs, AGENT_CLAIM_WINDOW_MS) has no release by its owner, and the first of two live writers to edit loses nothing while the one in mid change is shut out. Wanted: a writer can release its own claim on a named file, and an edit to a file another live writer already has open changes in is refused before it lands.

kit-bug-shape: cap:bug:a-one-line-edit-by-one-agent-locks-the-file-agai:ac59e73f
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Why the one line landed: the edit log shows both agents' first edits of dungeon.rs judged and let in at 12:07:00; a4db8605 had no claim on that file before that second (no edit of it in its record since 09:00; its change up to then was in other files). Two gaps in the guard allow that: it read the claims and wrote its own in separate steps, and a claim did not count while the file still showed no change against HEAD (the write not yet on disk). Which of the two fired that day is not known.

Fixed in rust/crates/hook-holder-beat: admission takes a turn per file and asks for claims again inside it; a claim on a clean file counts while its write is on its way (the admitted mark for files a build reads, 5 s of age for others). Without the second look, four writers judged at once were all admitted (tests/one_writer.rs, left 4 right 1); with it exactly one. An edit another check refuses drops its mark and holds nothing.

Release: `claims --done <file> ...` drops the caller's own claim on those files and nothing else. The gate (hooks/claims-release-gate.mjs and hook-claims-release-gate) stamps the call with the caller it saw in the hook payload; the script takes the writer from the stamp only. `--release` stays the main thread's; releaseClaims/releaseOwn joined the words a subagent may not name. The refusal of a claimed file now names the command. Tests: hooks/claims-done.test.mjs, parity a_done_call_is_stamped_as_the_hook_stamps_it.

Limits: a release does not commit: uncommitted lines stay in the tree and go with whoever commits the file next. Another SESSION's edit can still be refused by the session write ledger after a release. The JavaScript twin of the edit guard (hooks/legacy/holder-beat.mjs) has only the new message, not the race fix. A claim cannot protect a file the writer means to change but has not edited yet.

Published 1519b333. Passing a file on is not yet usable by a subagent in auto mode: see KIT-T2567.

## History
- [2026-12-29 12:11] (created) bug — A one-line edit by one agent locks the file against every other writer until that agent's run ends (up to 2 h), and the agent cannot…
- [2026-12-29 12:30] (landed) ef2d502c Admit one writer of a file at a time, and let a writer release a finished file (implements KIT-T2566)
