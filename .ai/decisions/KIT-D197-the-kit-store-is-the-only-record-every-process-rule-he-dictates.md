---
id: KIT-D197
title: The kit store is the only record; every process rule he dictates goes into the kit
summary: 
date: 2026-12-15
supersedes: 
source: 
implemented_by: 
no_work: rule line is being added to the standing-rules block by the agent working KIT-T1987
---


**Maintainer:** "NEVER EVER FUCKING _EVER_ PUT IMPORTANT DATA EXCLUSVELY __AAANNNNNY_WHERE EXCEPT CLAUDE FUCKING KIT. YOU CAN PARAPHRASE ELSEWHERE IF IT SURFACES IT EASIER, BUT IT IS _NOT_ THE FUCKING DATA STORE OF RECORD. MASSIVE FUCKING PROCESS FAILURE." and "EVEN IF IT FUCKING WASN'T _ANY_ PROCESS RULES I DICTATE GO INTO KIT." (2026-12-15, after Claude saved two review reports only in repo result files and a temp-directory draft.)

**Decision:** Important data (analysis, review reports, findings, decisions, rulings, plans of record) is stored in the claude-kit store first, through its verbs (`t note`, `t decide`, `t new`, `cap`), the same turn it is produced. A repo file, a temp file, a scratchpad or a reply may hold a copy or a paraphrase that surfaces it more easily; none of them is the record. Every process rule Chris dictates goes into the kit (the standing-rules block, `hooks/lib/rule-block.mjs`, and the contract) the same turn, whether or not it names itself a process rule.

**Why:** Temp and scratch locations are lost; repo result files are not the kit's store and are not found by `q`, orient or the gates. The kit exists so work survives a cleared context.

**Relates:** KIT-D070 (a plan-of-record home for sessions outside a repo; this ruling is the universal form: the kit store is the record for every session and project). [restates-ok: KIT-D070 covers only sessions with no .ai/; this is a universal ruling for all projects, stated by Chris as "AS UNIVERSAL RULINGS/RULES"]

**Rejected:** Treating a repo results file or a temp draft as the home of a report or rule.
