---
id: KIT-T2059
title: scripts/asked-again.test.mjs and scripts/broker/control.test.mjs spawn hooks/orient.mjs with the full live environment (...process.env:…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T22:12:28Z
updated: 2026-12-17T22:12:28Z
---

## Description
scripts/asked-again.test.mjs and scripts/broker/control.test.mjs spawn hooks/orient.mjs with the full live environment (...process.env: the real registry and kit store, 800+ open kit tickets, live agents) on the old registration path (no rules-apart flag), so the orientation overflows and the fitter cuts what they check: 'orient prints asked Nx under OPEN, awaiting a bill of work' and 'the orient hook prints the broker lines' fail on main and already failed at e8fb9cbb, before the rules-apart commits; fix: spawn through the hook test harness isolation (temp registry, CLAUDE_KIT_BUG_STORE, rules apart)

kit-bug-shape: cap:bug:scripts-asked-again-test-mjs-and-scripts-broker-:9c8e72eb
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-17 22:12] (created) bug — scripts/asked-again.test.mjs and scripts/broker/control.test.mjs spawn hooks/orient.mjs with the full live environment (...process.env:…
