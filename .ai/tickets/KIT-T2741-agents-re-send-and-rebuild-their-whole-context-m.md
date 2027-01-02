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

## History
- [2027-01-02 05:51] (created) bug — Agents re-send and rebuild their whole context; measured over 48 h to 2027-01-02 06:00Z, all projects.
