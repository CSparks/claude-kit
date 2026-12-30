---
id: KIT-D251
title: Routine usage of the kit processes should not open windows
summary: The kit's own processes, and what an agent's use of the kit starts, open no window. Other apps, games, what a project builds or runs, and anything opened for him or because he asked are not covered, and no gate or check blocks or flags their windows
date: 2026-12-30
supersedes: 
source: chat 2026-12-30 (GrooveGrid session), after about 14 Alt-Tab entries titled "claude-kit" and earlier window reports the same day; he stated the scope the same day
implemented_by: KIT-T2627
no_work: 
---


**Maintainer:** "When I alt-tab there are A SHIT TON of claude kit "windows" in the alt-tab picker." / "there shouldn't be ANY windows" / "KIT processes must never open a window. That rule doesn't apply to toher apps doing other things." / "And by that I also mean an agent's usage of the kit. If the agent is openign something for me in a browser or explicitly because I asked, that's different as well." / "Routine usage of teh kit processes should not open windows." (2026-12-30)

**Decision:** Routine usage of the kit processes should not open windows. That includes an agent's usage of the kit. It doesn't apply to other apps doing other things, nor to an agent opening something for him in a browser or because he asked.

**Assistant-added:** Routine usage is the kit's commands, hooks, services, scripts, scheduled jobs, publishes and test runs; a window is also a console, a flash or an Alt-Tab entry. Other apps include games and anything a project builds or runs, also when the kit's build commands started them. No gate or check blocks or flags a window outside the rule. The kit's own source starts programs in one shared place that keeps the kit's console away, and a test of that source fails on a start made another way. The kit's page tests use a browser build that has no window code, never the Edge or Chrome installed for him.

**Why:** The entries stayed in his Alt-Tab picker after the programs had ended. The same day kit programs had raised firewall prompts.
