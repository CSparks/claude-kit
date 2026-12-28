---
id: KIT-T2497
title: Design described to Chris from a peer session relay and from memory instead of the recorded rulings: wrong peer wording repeated…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-28T01:43:42Z
updated: 2026-12-28T02:28:45Z
---

## Description
Design described to Chris from a peer session relay and from memory instead of the recorded rulings: wrong peer wording about how machines are built was repeated, and a later architecture answer omitted the ruled design, although GG-D204/205/206/217 and RG-D233 held it. Root cause: nothing puts the matching decisions in front of the session before it states or relays a design (brief-decisions covers agent briefs only, not replies or peer messages).

kit-bug-shape: cap:bug:design-described-to-chris-from-a-peer-session-re:1823cd15
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A design question or a relayed design message brings the matching rulings with his words before the answer (rust/crates/hook-riders/tests/design_rulings.rs).

## Plan
1.

## Notes
Built: check design-rulings-notice (UserPromptSubmit, PostToolUse). On the real failing question it lists GG-D204, D205, D206, D214 to D217 with his quoted words, on the stores as they stand now. Limits: words alone decide; RG-D233 is not reached from GrooveGrid, whose store is not read as a rapid-game user's; a session that runs no hook gets nothing (KIT-T2455). hooks/README.md rows are not added: the file holds another writer's edits.

## History
- [2026-12-28 01:43] (created) bug — Design described to Chris from a peer session relay and from memory instead of the recorded rulings: wrong peer wording repeated…
- [2026-12-28 01:45] (comment) @claude: Chris, 2026-12-27, verbatim: "THE ONLY FUCKING THING THAT MEANS ANYTHING TO ME IS THAT THIS SHIT GETS BETTER AND DOESN'T (full comment #1 in ## Notes)
### comment #1 [2026-12-28 01:45] @claude
Chris, 2026-12-27, verbatim: "THE ONLY FUCKING THING THAT MEANS ANYTHING TO ME IS THAT THIS SHIT GETS BETTER AND DOESN'T FUCKIGN HAPPEN AGAIN AND THE ONLY GOVERNANCE IS CLAUDE FUCKIGN KIT AND THAT IS WHY IT EXISTS." Two parts, both with agent a9ef45fd9411700b0: (1) recorded rulings reach a session before it describes or relays a design; (2) a session whose kit hooks are not running says so (KIT-T2455).
- [2026-12-28 02:13] (comment) criterion added: A design question or a relayed design message brings the matching rulings with his words before the answer (rust/crates/hook-riders/tests/design_rulings.rs).
- [2026-12-28 02:14] (comment) ticked: A design question or a relayed design message brings the matching rulings with his words before the answer (rust/crates/hook-riders/tests/design_rulings.rs).
- [2026-12-28 02:28] (status) todo → review
