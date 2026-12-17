---
id: KIT-T2016
title: orientation byte budget: the standing-rules block (5710 of 9244 usable bytes) plus the unshortenable bill-of-work, retrieval and identity…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T06:52:59Z
updated: 2026-12-17T17:58:36Z
---

## Description
orientation byte budget: the standing-rules block (5710 of 9244 usable bytes) plus the unshortenable bill-of-work, retrieval and identity blocks leave about 11 bytes of headroom in the isolated resume drill, so the In-flight agents and ORPHAN shell rows are cut to a header whenever the machine adds a stale-instructions warning or a LIVE agents block; agent-roster.test resume drill (2) and model-tag.test orient cases (2) are red on this machine for that reason, and a live session's orientation is 12.3 KB and spills to a file. Needs a ruling on what yields first: In-flight rows, the q guide, or the rules block

kit-bug-shape: cap:bug:orientation-byte-budget-the-standing-rules-block:a7d52818
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Numbers: roster drill orientation 10246 bytes in full; without the stale-instructions warning and LIVE agents block it fits at 9243 of 9244 usable bytes with the In-flight rows kept; with them the header-only pass reaches the In-flight block before the q guide. This needs a decision on what yields first, not a fix agent.

Built per KIT-D199: the q search guide is first in the yield order and becomes a pointer (header plus pointer line) on the first pass; nothing else changed order, the budget is unchanged. Drill on this machine (real environment): full orientation 10085 bytes against 9244 usable; the guide pointer saves 643 (841 to 198), leaving 9442, so 198 bytes over; the header-only pass then still reaches the In-flight block (288 to 191) before the LIVE agents block, and the two drill cases and two model-tag orient cases stay red. Cause: the out-of-date global instructions warning (220 bytes). Replay without only that warning, LIVE agents block present: 9222 of 9244, In-flight rows kept. Rerunning bootstrap clears the warning on this machine; nothing else was cut.

Recheck after bootstrap (2026-12-17). Measured, the drill's orientation in the test's real environment, block bytes full to fitted, usable budget 9244: stale warning gone (0); standing rules 5710/5710; project orientation 149/149; bill of work 434/434; retrieval 369/369; search guide 841/198; dispatch proposal 179/179; recent commits 37/37; fresh commits 210/210; working tree 161/123; In-flight agents 288/191 (rows lost); LIVE agents on this machine (3) 503/503; open work 109/109; identity 1029/1029 (1110 printed with the cost line). Full 10018. Cause: the agent-roster and model-tag tests inherited this PC's real ~/.claude, so the LIVE agents block listed other sessions' live agents (503 bytes) and the composed-file stamp check read the real file; the fixture's size depended on what else ran on the machine. Fix: both tests give their hooks an empty CLAUDE_HOME, as test-harness does, and the drill now also asserts its orientation is over budget (the search guide shows as a pointer), so it still proves running agents survive an over-budget orientation. Isolated: full 9411, fitted 8872 of 9244, search guide 737/198, every other block whole. Not changed, for a decision: in a real session the LIVE agents block still yields after the In-flight block; with this machine's 3 live agents, letting it yield first to its header would save about 350 of the 198 bytes still over, and the fresh-commits block about 55.

Correction to the previous note: the LIVE agents saving is an estimate, not measured: a header plus pointer line is about 195 bytes, so cutting the 503-byte block saves about 300 bytes, still more than the 198 over. The fresh-commits figure (210 to 154, 56 saved) was measured in an earlier fit.

KIT-D200 built: the LIVE agents block is second in the yield order and shrinks to its header (no rows kept); a live agent of this project with no in-flight roster row is also listed in its own In-flight block (In-flight priority), so it is never lost from both. live-agents.test orient case: its fixture is over budget, so under the ruling the LIVE rows move to the full text; the case now checks the header with its counts inline and every row and flag in the full text the pointer names. Measured, this PC's real pits-compression orientation (fitter before = 73ddc617, after = this change), usable 9244: full 18499, fitted before 12747, after 12747, printed 12828, so it still spills. Blocks no rule can shorten: standing rules 5710, OPEN kit tickets 1595, identity 1029, bill of work 434, retrieval 369, kit decisions last 3 d 332, stale git lock 286, dispatch proposals 173, zombie doing 135, thin summaries 122, project orientation 118: 10303 together, over the budget alone. Every shortenable block is already a header: search guide 1021 to 242, LIVE 521 to 189, In-flight 383 to 235, own no-row In-flight 272 to 185, open work 1131 to 140, decisions 787 to 148, plan 806 to 176, working tree 746 to 168, recent commits 736 to 144, SESSION 494 to 294, ruled-not-built 738 to 267, unpromoted 562 to 257. In-flight rows are still cut on the real PC; no further cut made.

Measured whether the standing rules print twice at session start (scratch registry copy and cache folder, pits-compression, after 903ffbd9). Registration, SessionStart in the plugin hook list: the orientation hook has no matcher and runs on startup, resume, clear and compact; the gate digest hook has the compact matcher and prints only on compact. Runs: on startup, resume and clear the gate digest printed 0 bytes and the orientation 12751 bytes holding the whole 5709-byte rules block; on compact the gate digest printed 7424 bytes and the orientation 12751, each holding the whole block, byte-identical (both come from lib/rule-block). So the block is duplicated on compact only; startup, resume and clear get it once, from the orientation. Real orientation full 18499, fitted 12670 against 9244. With the rules copy left out (in memory): full 12789, fitted 8830, fits, In-flight blocks whole; that applies on compact only, since the other sources would then get no rules at all. Required by: KIT-D172 (the block is the first text of the session start output and is restated after every compaction and clear); rule-block.test (the orientation prints the block as its very first lines; the digest restates it on compact and prints nothing on startup); orient-overflow.test (the rules block survives whole and first). On startup, resume and clear the 3426 bytes over cannot come from the rules; blocks no rule shortens, measured earlier: OPEN kit tickets 1595, identity 1029, bill of work 434, retrieval 369, kit decisions last 3 d 332, stale git lock 286, dispatch proposals 173, zombie doing 135, thin summaries 122, project orientation 118.

KIT-D201 built. A new start hook prints the rules block whole on every source as its own message; its registration (first in the SessionStart list) passes --rules-apart to the orientation and the compaction digest, which the launcher turns into an environment value, and those two then leave the block out. A session started from an older registration passes no flag, so it keeps the block from the orientation (and the digest on compact): no mix of old and new registration or runtime prints zero copies. Measured on pits-compression through an in-process import, not a spawned hook: rules message 5710 bytes on startup, resume, clear and compact (per-message ceiling 9500); orientation the same on every source, full 12502, printed 8963 with the cost line, inside the 9500 ceiling, In-flight block bodies 4 and 5 lines in full and printed (whole); gate digest on compact 1714 bytes without the rules. Order: not guaranteed. The registration puts the rules hook first, but this session's compact start showed the gate digest (registered last) before housekeeping and the orientation (registered first), so the harness shows hook messages in finishing order, not registration order; the rules hook only prints a constant, so it should finish first, without a guarantee. Rollout: the checkout is the plugin root, so a new session reads the new registration at once; before the runtime is published the new hook is absent and is skipped, and the old orientation ignores the flag, so the rules still print once.

## History
- [2026-12-17 06:52] (created) bug — orientation byte budget: the standing-rules block (5710 of 9244 usable bytes) plus the unshortenable bill-of-work, retrieval and identity…
- [2026-12-17 06:53] (landed) 3dcd74d4 tickets: the orphan-shell red tests go to review with their causes; the orientation byte budget is filed for a ruling (i
- [2026-12-17 06:58] (landed) f9ce7d8d tickets: real-folder and quiet-machine measurements for the orphan-shell lookup and the orientation budget (implements K
- [2026-12-17 16:26] (status) todo → doing
- [2026-12-17 16:30] (status) doing → review
- [2026-12-17 16:31] (landed) 72b85cbd orientation budget: the q search guide becomes a pointer before any other block yields, so the In-flight agents and ORPH
- [2026-12-17 16:43] (landed) 73ddc617 tests: agent-roster and model-tag run their hooks with an empty Claude home, so this machine's live agents and composed-
- [2026-12-17 16:57] (status) review → doing
- [2026-12-17 17:07] (status) doing → review
- [2026-12-17 17:08] (landed) 1846fdd2 orientation budget: after the search guide, the machine-wide LIVE agents list shrinks to its header before this project'
- [2026-12-17 17:18] (landed) b92f6fde tickets: session-start rules copies measured per start source, and the orientation with the copy left out (implements KI
- [2026-12-17 17:20] (landed) e8fb9cbb tickets: the rules copies per start source and the orientation without the compact copy, measured; the hook-entry gate m
- [2026-12-17 17:45] (status) review → doing
- [2026-12-17 17:58] (status) doing → review
