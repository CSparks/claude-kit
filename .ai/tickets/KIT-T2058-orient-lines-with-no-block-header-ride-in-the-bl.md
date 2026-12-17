---
id: KIT-T2058
title: orient lines with no block header ride in the block above them and are cut with it: the UAT handoff line (hooks/orient.mjs pushes…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T22:12:02Z
updated: 2026-12-17T22:40:13Z
---

## Description
orient lines with no block header ride in the block above them and are cut with it: the UAT handoff line (hooks/orient.mjs pushes orientLine bare, right after the q search guide, which the fitter cuts first) and the broker lines (hooks/lib/orient/agents.mjs pushes '', ...brokerLines bare); any orientation over budget, e.g. every pits-compression start, loses an overdue UAT notice; uat-day.test 'orient shows the overdue line with the hours' fails on main and already failed at e8fb9cbb, before the rules-apart commits

kit-bug-shape: cap:bug:orient-lines-with-no-block-header-ride-in-the-bl:14d56478
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-17 22:12] (created) bug — orient lines with no block header ride in the block above them and are cut with it: the UAT handoff line (hooks/orient.mjs pushes…
- [2026-12-17 22:15] (status) todo → doing
- [2026-12-17 22:32] (comment) @claude: Fix: a one-line notice now starts its own block (asBlock in hooks/lib/orient/common.mjs prefixes '--- ' unless the line  (full comment #1 in ## Notes)
### comment #1 [2026-12-17 22:32] @claude
Fix: a one-line notice now starts its own block (asBlock in hooks/lib/orient/common.mjs prefixes '--- ' unless the line already starts with '--- ', '!! ' or '=== '; BLOCK_START is exported from orient-budget.mjs so the fitter and the sections share one rule). Lines found with no block header, all fixed: (1) the UAT handoff line, overdue or not (orient.mjs), which rode in the q search guide, cut first; (2) the publish follow-up line when passed or running (notices.mjs), same; (3) the models line when fresh (notices.mjs), same; (4) the GATES line (notices.mjs identity()), which rode in whatever block came before it (an OPEN, RULED or RED BY DESIGN list): moved into the RETRIEVAL FIRST block, which is never cut, as '  q gates agent|plan|question|source   read first (KIT-D147)', costing no header bytes; (5) the broker status line and its rows (agents.mjs), which rode in the LIVE agents or In-flight block. Checked and already headed: the composed-instructions warning (!!, and first), health and data-sync warnings (!!), dispatch drift and proposals (!!), main-thread notice (!!), devices, kit tickets, broker no-daemon, asked-again, concerns, directives, identity, framework first/contract/lessons, promotions, doc tree, rulings, ruled, signed, red-by-design, worktree, fresh commits, prior work, drift, SESSION, roadmap, lineage, decisions, kit decisions, open work, mentions, zombies, thin summaries, governs, in-flight, successor, live agents, orphans. Real pits-compression start measured: the UAT handoff line (184 B), the publish follow-up (108 B), the models line (79 B) and the broker lines (62 B) were all being cut and now print; 8,880 bytes printed. New hooks/orient-notice-blocks.test.mjs: 10 of its checks failed on the old code, 13 pass now. orient.test budget case now 4,198 of 4,200 chars.
- [2026-12-17 22:32] (landed) f51ed635 orientation notices start blocks of their own, so an over-budget start no longer cuts the UAT, follow-up, models and bro
- [2026-12-17 22:40] (status) doing → review
