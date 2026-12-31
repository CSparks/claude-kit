---
id: KIT-T2686
title: Process failure (marblequest, coordinator, 2026-12-31): the terraced land solver (rg-worldgen segments/draft.rs, about 7000 lines) was…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-31T20:16:10Z
updated: 2026-12-31T20:36:08Z
---

## Description
Process failure (marblequest, coordinator, 2026-12-31): the terraced land solver (rg-worldgen segments/draft.rs, about 7000 lines) was built as one hand-ordered function beside the framework's own node system (rg-worldgen layer/graph.rs, manifest), though the standing ruling says world generation is pluggable modules. Root cause: the briefs' framework-checked tag was filled with crate names, and nothing asked whether new generation steps are nodes with declared inputs. Prevention: a plan or build brief that adds world generation steps must name the layer graph nodes it adds, or why not.

kit-bug-shape: cap:bug:process-failure-marblequest-coordinator-2026-12-:24259093
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Correction from the coordinator, 2026-12-31: the modular node system of RapidGame is rg-machines (rust/core/rg-machines: machine types with knobs and typed jacks), not the layer graph of rg-worldgen named in the description. The coordinator named the wrong system because it searched for node and graph, while the crate index says machines and jacks. So the message of the check names rg-machines and rg-tool-world-editor.

Done in hook-dispatch-rules (dispatch_worldgen.rs), used by the dispatch hook, the plan exit hook and the draft check. Form: [framework-checked: rg-machines, rg-worldgen; machines: terraces reads heights, roads; woods reads terraces], or machines: none: <why>. Asked: a plan or a build, greenfield or targeted-change brief that cites rg-worldgen in its framework-checked or paths tag, or puts world generation, overworld, open world, mainland or terraced land beside an adding word. Passes unasked: jobs fix and refactor, read-only briefs, and a headline that opens with fix, test, draw and the like. Measured on the 1086 recorded briefs of all projects, against a test index: 22 asked, 17 in marblequest, the land segments brief among them; five in road-generator, one of which (a study) passes since. Not checked: whether the named machines exist or whether the code then uses them. Live only after a publish.

## History
- [2026-12-31 20:16] (created) bug — Process failure (marblequest, coordinator, 2026-12-31): the terraced land solver (rg-worldgen segments/draft.rs, about 7000 lines) was…
- [2026-12-31 20:36] (status) todo → review
