---
id: KIT-D241
title: All of this needs logs
summary: The build coordination is logged so that the next problem comes with receipts
date: 2026-12-27
supersedes: 
source: conversation 2026-12-27 (Chris)
implemented_by: 
no_work: 
---


**Decision:** All of the build coordination work needs logs.

**Maintainer:** "All of this needs LOGS. Because the next time this shit is a problem, I need receipts."

**Why:** He needs receipts the next time it is a problem.

**Rejected:** nothing was put forward against it.

**Assistant-added:** Proposed contents: one line for each edit that waited or was refused (time, project, agent, file, the build that held it, who started that build, how long, how it ended) and one for each build (who asked, who shared it, queued, started and ended when, result), each with the kit version that was running. One command prints them for a project and a time span. Each slice ships its own part of the log.

**Relates:** KIT-D240, KIT-D190, KIT-D218.
