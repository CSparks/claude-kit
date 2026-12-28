---
id: KIT-T2157
title: Block message and contract tell an agent a refused act needs no prevention; shell reads and heredoc drafts keep recurring
type: bug
status: todo
priority: high
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-22T20:04:48Z
updated: 2026-12-22T20:04:48Z
---

## Description
Three refusals in one session (pits-compression main thread, 2026-12-22), all the agent's own process failures:
1. store-grep: a batched Bash call read a ticket file with a shell text tool instead of `q show`.
2. one-file-search: a batched Bash call read a line range of a named file with a shell text tool instead of Read.
3. source-shell-write: a Bash call wrote Markdown drafts with heredocs instead of the Write tool.
Each refusal also threw away every other segment of its batch.

Root cause A: the standing-rules lines state the rule in general terms ("Read reads a file", "Edit source only with Edit and Write") and do not name the shell habits that break it when an agent batches reads or writes drafts. The agent learns the detail only from the refusal.

Root cause B: hooks/lib/block-triage.mjs (TRIAGE_SHORT and the full text) and the global contract's triage bullet say a stopped refusal is counted only, with no ticket and no dispatch. The standing rule says "A process failure, refusals too, gets a prevention that turn". The agent followed the weaker text and dismissed its own failure. Chris: "If they're you're own, you're just as much responsible for preventing future agents from making them."

Wanted: the guidance reaches future agents before their first call, and the contradiction is gone. No gate is loosened.

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked as possible duplicates and judged different work (--not-dup): KIT-T1720, KIT-T1875, KIT-T1077

HELD (another writer has uncommitted edits in these files on 2026-12-22): user-config/CLAUDE.global.md, HOOK CONTRACT bullet Triage every block. Replace the sentence that starts "A refusal that already stopped the act" through "(KIT-T1894)." with: "A refusal that already stopped the act (a shell read or tree search refused before it ran) is still a process failure: find its root cause and build a prevention for future agents that turn (KIT-D194): join the open ticket for the same shape, or file one, and dispatch (a subagent reports it to its coordinator)."
Same hold, the 20 agents/*.md files, section Hook blocks - triage first. Replace the sentence "A refusal that already stopped the act (...) is counted in the reply and files no ticket and orders no dispatch; a failure that reached Chris still gets a ticket and a fix agent (KIT-T1894)." with the same sentence as above. No generator for that section was found under scripts/ by q, so it is a hand edit per file. After both, add a test beside block-triage.test.mjs line 54 that neither text says "files no ticket".

Correction to the held text: the replacement sentence ends "...(a subagent reports it to its coordinator); a failure that reached Chris still gets a ticket and a fix agent (KIT-T1894)." Checked scripts/sync-rule-block-agents.mjs: it rewrites only the replacement table and the standing-rules block of agents/*.md, not the triage section, so that section is a hand edit in each file.

2026-12-24, state. The block message half is landed (7ca8e6c5: block-triage.mjs and its test; orientation names the habits and the lost batch). Two new coordinator cases from 2026-12-23 (a range read of docs/CHOICES.toml; a heredoc script in a command naming the machine registry) get their read forms at session start: the ledger line in hooks/lib/orient/notices.mjs and a registry-guard entry in hooks/lib/refused-habits.mjs. Agent cases on 2026-12-24: the indexed PIPESTATUS form, refused by hook-entry-run (the SubagentStart guide already names it); hand edits of ticket Notes, refused by store-write, now a store-write entry in refused-habits.mjs (main-thread start-up text, and the lead of a subagent's repeat refusal). hooks/habit-reminder.test.mjs: 3 new cases failed before, 19 passed after.

The held files were still uncommitted on 2026-12-24; the pair to apply, checked against them that day: user-config/CLAUDE.global.md lines 365-367 and one line in each of the 20 agents/*.md (agents/implementer.md line 141), old and new sentences as quoted above with the corrected ending. Then recompose ~/.claude/CLAUDE.md with the kit's bootstrap.

Exact pair for the held files. Old: 'A refusal that already stopped the act (a shell read or tree search refused before it ran) is counted in the reply and files no ticket and orders no dispatch; a failure that reached Chris still gets a ticket and a fix agent (KIT-T1894).' New: 'A refusal that already stopped the act (a shell read or tree search refused before it ran) is still a process failure: find its root cause and build a prevention for future agents that turn (KIT-D194): join the open ticket for the same shape, or file one, and dispatch (a subagent reports it to its coordinator); a failure that reached Chris still gets a ticket and a fix agent (KIT-T1894).'

One more agent case on 2026-12-24: a git read in the same command as set -o pipefail, refused by source-shell-write. The guide line for a lone git call named only export; it now names set too (hooks/agent-gate-guide.test.mjs 27 passed, subagent-guide-size 7 passed).

## History
- [2026-12-22 20:04] (created) bug — Block message and contract tell an agent a refused act needs no prevention; shell reads and heredoc drafts keep recurring
- [2026-12-24 07:25] (edit) Notes replaced
- [2026-12-24 07:28] (landed) 42fc296e Session start gives the read forms for the ledger, the machine registry and ticket changes (implements KIT-T2157)
- [2026-12-24 07:40] (edit) Notes replaced
- [2026-12-24 07:50] (landed) 1b156994 Ticket notes: the held replacement lines are restored above the landing state (implements KIT-T2157)
- [2026-12-24 07:53] (landed) 88a4d0be Ticket history: the landing lines of the seven fixes (implements KIT-T2157, KIT-T2230, KIT-T2231, KIT-T2237, KIT-T2241,
- [2026-12-24 07:54] (landed) 0cc172e4 Ticket notes: the exact old and new sentence for the held files (implements KIT-T2157)
- [2026-12-24 08:35] (landed) 933a8d13 The lone-git-call guide line names set beside export (implements KIT-T2157)
- [2026-12-24 08:36] (landed) 7a2b48ee Ticket history: the landing line of the guide fix (implements KIT-T2157)
