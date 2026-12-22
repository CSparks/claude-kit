---
id: KIT-N014
title: KIT-T2154 Cause: the accepted decision KIT-D208 (commit 01e4ee8a) moved the opus and sonnet aliases to 5.6 and tests spelled 5.5.
created: 2026-12-22T16:45:47.052Z
links: []
---

KIT-T2154 Cause: the accepted decision KIT-D208 (commit 01e4ee8a) moved the opus and sonnet aliases to 5.6 and tests spelled 5.5. The guard was right. Tests now read the display version from the capability table (aliasDisplay in hooks/test-harness.mjs): gate-protocol 68/0, dispatch-label 34/0, model-tag 68/0, panel-rows 30/0, agent-roster 52/0, gate-dry-run 36/0, live-agents 16/0, model-refresh 23/1 (the remaining check has another cause, ticketed separately with question-brief-turn 21/2).

<!-- One note per file (atomic — KIT-D009). IDs KIT-N### (e.g. KIT-N001). Allocate with
     next-id.mjs (KIT-T009). Observations the router classifies as `notes` land here. -->
