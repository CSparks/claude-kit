---
id: KIT-T2059
title: scripts/asked-again.test.mjs and scripts/broker/control.test.mjs spawn hooks/orient.mjs with the full live environment (...process.env:…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T22:12:28Z
updated: 2026-12-17T22:40:18Z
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
- [2026-12-17 22:33] (status) todo → doing
- [2026-12-17 22:36] (comment) @claude: Fix: both orient cases now spawn through the hook test harness's hook() (temp registry, temp Claude home) on the registe (full comment #1 in ## Notes)
### comment #1 [2026-12-17 22:36] @claude
Fix: both orient cases now spawn through the hook test harness's hook() (temp registry, temp Claude home) on the registered path (CLAUDE_KIT_RULES_APART=1), with no data-sync alert. asked-again passes its own store as CLAUDE_KIT_BUG_STORE and CLAUDE_KIT_DB explicitly, because the harness copies process.env at import, before the test sets them. broker/control imports the harness inside its orient case only, so the harness's clock and plugin root never reach the daemon cases before it; its kit store is an empty path. Every check kept. asked-again 7/7, broker/control 4/4.
- [2026-12-17 22:39] (landed) 5f54559e asked-again and broker/control run orient isolated, on the registered path, not against this PC's registry, store and ag
- [2026-12-17 22:40] (status) doing → review
