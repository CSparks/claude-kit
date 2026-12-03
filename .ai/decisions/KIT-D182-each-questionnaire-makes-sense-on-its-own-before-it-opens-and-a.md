---
id: KIT-D182
title: Each questionnaire makes sense on its own before it opens, and a commentary-only or thin summary is a process failure
summary: A pre-call check requires each question to name what is decided and each option to say what it does on a real example; the after-call audit flags a commentary-only or thin summary as a process failure. The summary block stays above the call, never inside it.
date: 2026-12-03
supersedes: 
source: GrooveGrid session 2026-12-03, questionnaire answer and two messages to the coordinator, on KIT-T1741
implemented_by: 
no_work: 
---


**Maintainer:** Asked "How should the tooling stop a questionnaire reaching Chris without its explanation?", Chris chose "(Recommended) Check before asking": "Before the dialog opens, each question must name what is decided and each option must say what it does on a real example, so the dialog makes sense alone; questions get longer."

**Maintainer:** "After all teh shit we've been through over this questionnaire issue, I don't even know why the fuck you have to ask."

**Maintainer:** "Or why it wasn't throwing a process failure already."

**Decision:**
1. Prevention, before the call: each question line names what is being decided in plain words, and each option description says what that option does on a concrete example (a named thing, a number, a quoted name, "for example", "such as"), so the dialog makes sense with nothing else on screen. The questionnaire gates refuse a dialog that does not.
2. Detection, after the call: a questionnaire whose only summary above it is commentary (stored as a shortened copy, which the maintainer may not see while the dialog is open), or whose summary is under the word bar, is a process failure: the audit files it through the kit's process-failure path and names the filing in its report.
3. The summary block keeps its place (KIT-D173). This narrows KIT-D173's "each question stays one short sentence plus its options" and RDG-D145's "The question text and option descriptions stay short": they stay free of the summary block but are no longer kept bare; each carries what it decides and an example of its effect.

[amends: KIT-D173]

**Why:** In GrooveGrid on 2026-12-03 a questionnaire ("What does saving an ensemble capture?") reached the maintainer with only a 60-word commentary status line above it; the after-call audit accepted commentary at a 20-word bar and filed nothing. Since RDG-D145, 88 of 144 questionnaires carried only commentary above them, and both "no summary" complaints in that time came from that group.

**Rejected:** a protocol sentence alone (nothing stops a repeat); putting the summary block back into the question (RDG-D145 stands).

**Assistant-added:** Relates KIT-D153, KIT-D173, KIT-D151 (a first call refused by this check is passed first-try through the `q gates question --draft` dry run), KIT-D168 (the filed process failure), RDG-D145, KIT-T1741, KIT-T1465, KIT-T1467.
