---
id: KIT-T2741
title: Agents re-send and rebuild their whole context; measured over 48 h to 2027-01-02 06:00Z, all projects.
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2027-01-02T05:51:41Z
updated: 2027-01-02T05:51:41Z
---

## Description
Agents re-send and rebuild their whole context; measured over 48 h to 2027-01-02 06:00Z, all projects. Agents: 47 runs, 8841 steps, average context 231k, 1890M tokens re-read from cache, 150M newly cached; 504 steps rebuilt the whole context (97.9M), 347 of them after a gap of over 5 minutes, 336 after a message resumed the agent, 168 after a tool result. Main sessions: 7 runs, 4493 steps, 253k average, 1106M re-read, 90 rebuilds. Cause 1: subagent cache lives 5 minutes (all 145M cached at 5m; the main conversation gets 1 h), while builds and warm reuse leave longer gaps. Cause 2: agents run to 600-700k with up to 1176 steps, so each small step re-sends all of it. Options to put to Chris: subagentPromptCacheTtl 1h (estimate, standard price ratios: agents' total cost down about 8 percent, writes cost more but 77M of rebuilds go); hand over to a fresh agent at a task boundary when the context is large and a resume comes after 5 minutes, which touches KIT-D149 (no size limit); batch small steps. Waste detector of KIT-D149 should count rebuilds and report tokens per run. Chris: 'Another agent burned MILLLIONS of tokens yesterday by constantly re-reading it's context. SOmething is fucked.'

kit-bug-shape: cap:bug:agents-re-send-and-rebuild-their-whole-context-m:ecc538e3
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Replay of 48 agent runs (48 h to 2027-01-02, one-hour cache, standard price ratios from memory: read 0.1, save 2, output 5). Cost against no limit, when a fresh agent re-reads 30k / 60k / 100k: limit 200k -3.1 / +8.9 / +43.2 percent; 300k -2.4 / +2.8 / +9.6; 400k +2.0 / +2.8 / +4.0; 500k +1.2 / +1.7 / +2.4. So the size limit does not pay for itself, and the statement given to Chris before he ordered it ('should save much more') was wrong. Recommendation: remove both sizes, keep the run record and the one-hour cache. Parked for his morning questionnaire; the limit stays on until he rules.
### comment #1 [2027-01-02 07:05] @claude
Maintainer, relayed by the coordinator 2027-01-02: "I would raise that limit." Sizes raised to 400k (no new job) and 500k (wind down); a run is wasteful for 3 or more full rebuilds only. This replaces the parked recommendation to remove both sizes.

## History
- [2027-01-02 05:51] (created) bug — Agents re-send and rebuild their whole context; measured over 48 h to 2027-01-02 06:00Z, all projects.
- [2027-01-02 06:21] (landed) e2981bcf A large agent gets no new job and is told to wrap up; wasteful runs are counted (implements KIT-T2741)
- [2027-01-02 06:40] (landed) eb839981 The agent sizes are read from the kit's table, and a brief's stop condition opens no door (implements KIT-T2741)
- [2027-01-02 07:05] (comment) @claude: Maintainer, relayed by the coordinator 2027-01-02: "I would raise that limit." Sizes raised to 400k (no new job) and 500 (full comment #1 in ## Notes)
