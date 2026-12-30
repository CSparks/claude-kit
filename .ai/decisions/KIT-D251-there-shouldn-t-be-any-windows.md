---
id: KIT-D251
title: there shouldn't be ANY windows
summary: No kit process, hook, service, script or test run ever creates a window: no console, no flash, no Alt-Tab entry
date: 2026-12-30
supersedes: 
source: chat 2026-12-30 (GrooveGrid session), after about 14 Alt-Tab entries titled "claude-kit" and earlier window reports the same day
implemented_by: KIT-T2627
no_work: 
---


**Maintainer:** "When I alt-tab there are A SHIT TON of claude kit "windows" in the alt-tab picker." / "there shouldn't be ANY windows" (2026-12-30)

**Decision:** Nothing the kit starts creates a window: no console, no flash and no Alt-Tab entry. It holds for its commands, hooks, services, scripts, scheduled jobs and test runs. [not his words]

**Assistant-added:** Programs are started in one shared place that keeps the window away, and a check fails on a start made another way. A page test uses a browser build that has no window code, never the Edge or Chrome installed for him. The test runs of a game stay visible (KIT-D250): that ruling is about games, this one about the kit's own programs.

**Why:** The entries stayed in his Alt-Tab picker after the programs had ended. The same day kit programs had raised firewall prompts.
