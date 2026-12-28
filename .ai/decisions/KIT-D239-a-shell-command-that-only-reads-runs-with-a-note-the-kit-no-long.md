---
id: KIT-D239
title: A shell command that only reads runs with a note; the kit no longer refuses it over quoting or search tool
summary: Chris chose to run read-only shell commands with a one-line note; commands that change files are judged as before
date: 2026-12-27
supersedes: 
source: conversation 2026-12-27 (AskUserQuestion)
implemented_by: KIT-T2506
no_work: 
amends: KIT-D119
revised: 2026-12-28
---


**Decision:** A shell command that only reads is run, with one line naming the preferred tool, when a gate dislikes its quoting or the search tool it uses. It is not refused, and the other commands in the same call run too. Commands that change files are judged exactly as before.

**Maintainer:** 2026-12-27, by questionnaire, asked "What should the kit do with a shell command that only reads, when it dislikes the quoting or the search tool used?": "(Recommended) Run it with a note". He opened the session with: "CLEARLY this shit is not ready for prime time and has been fucking everything up for the past two days."

**Why:** Read-only calls such as a plain git log were refused, and every other command in the same call was dropped with them.

**Accepted cost:** agents will sometimes search without q.

**Rejected:** keeping the refusal.

**Assistant-added:** Amends KIT-D119 and KIT-D124 for read-only commands only. A command whose effect cannot be told stays refused.

**Relates:** KIT-D119, KIT-D124, KIT-D134, KIT-D181, KIT-D190.
