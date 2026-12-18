---
id: KIT-D204
title: The text in the message carrying a questionnaire holds only what that questionnaire decides
summary: The message that carries an AskUserQuestion holds only what is decided, what each option does and costs, and the recommendation; no block triage, process-failure note, hook or gate report, landing receipt or status of other work. An owed triage or receipt waits for the first reply after the dialog.
date: 2026-12-18
supersedes: 
source: pits-compression session 2026-12-17, after a questionnaire resend opened with a block-triage line about Claude's own refused attempt
implemented_by: KIT-T2071
no_work: 
---


**Maintainer:** "DON'T TELL ME ABOUT YOUR MOTHERFUCKING PROCESS FAILURES IN THE FUCKING SUMMARY FOR THE MOTHERFUCKING QUESTIONNAIRE. THAT'S A FUCKIGN PROCESS FIALURE. YOUR SUMMARY MUST CONTAIN ONLY THE INFORMATION ABOUT THE FUCKING QUESTIONNAIRE."

Context: a questionnaire was refused by the question-summary-kept gate; the refusal asked for a resend, and the block-triage rule (KIT-D154) orders the triage "in the next reply, before anything else". The resend therefore opened with "The questionnaire was refused once before it reached you: a process slip of mine (the summary also has to be saved with the dry run), now done." above the decision summary. Chris rejected the dialog.

**Decision:** The text in the message that carries an AskUserQuestion (the plain summary above the call, and every text block of that message) holds only what is being decided, what each option does and costs, and the recommendation. Nothing else goes in that message: no block triage, no process-failure note, no hook or gate report, no landing receipt, no status of other work. A triage or receipt that is owed waits for the first reply after the dialog, a message with no questionnaire. A resend after a refused questionnaire repeats only the decision summary.

This amends KIT-D154: its "say which in the next reply, before anything else" means the next reply that carries no questionnaire. It narrows KIT-D173 and KIT-D153 (the summary they require is the only text the message holds) and adds a gate beside KIT-D182's.

[amends: KIT-D173]
[amends: KIT-D154]

**Relates:** KIT-D153, KIT-D182

**Rejected:** opening the questionnaire message with the triage line for a refused earlier attempt (what happened on 2026-12-17).

**Why:** Chris reads the summary to make the decision; anything else in it is noise and, in his words, itself a process failure.

**How to apply:** the question gate `summary-only` refuses a questionnaire whose summary talks about a block, gate, hook, refusal, process failure or slip, kit bug or a commit receipt; `q gates question --draft` runs it.
