---
id: KIT-D236
title: A build waits only for another writer's edits that were already under way when it asked
summary: Chris chose a shorter build wait over the 630 second one, accepting that a build may sometimes compile a half-made edit
date: 2026-12-27
supersedes: 
source: 
implemented_by: KIT-T2449
no_work: 
---


**Decision:** When several writers share one crate, a queued build waits only for edits that were already under way when the build asked. An edit that begins after the build asked never pushes it back.

**Maintainer:** answered a questionnaire on 2026-12-27: "When several agents edit MarbleQuest at once, which unfinished edits should a build wait for before it starts?" with "Only earlier edits".

**Why:** The wait could last 630 seconds, while a foreground call lives about 170 seconds, so an agent's call ended before its build started and the agent stopped early. On 2026-12-27 at 18:11Z, 13 marblequest builds were parked this way, the oldest for 792 seconds.

**Accepted cost:** a build may compile an edit half-made, fail, and need a second run.

**Rejected:** waiting for every edit, including those that begin after the build asked.
