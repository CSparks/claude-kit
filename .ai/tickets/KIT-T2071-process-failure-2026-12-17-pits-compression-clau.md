---
id: KIT-T2071
title: Process failure 2026-12-17 (pits-compression): Claude opened the message carrying a questionnaire with a block-triage line about its own…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-18T03:17:13Z
updated: 2026-12-18T03:50:00Z
---

## Description
Process failure 2026-12-17 (pits-compression): Claude opened the message carrying a questionnaire with a block-triage line about its own refused earlier attempt, above the decision summary. Chris: "DON'T TELL ME ABOUT YOUR MOTHERFUCKING PROCESS FAILURES IN THE FUCKING SUMMARY FOR THE MOTHERFUCKING QUESTIONNAIRE. THAT'S A FUCKIGN PROCESS FIALURE. YOUR SUMMARY MUST CONTAIN ONLY THE INFORMATION ABOUT THE FUCKING QUESTIONNAIRE." Root cause: the block-triage rule orders the triage 'in the next reply, before anything else' and the questionnaire refusal message asks for a resend, so the next message is the questionnaire and the triage lands in its summary; no gate checks that the text above an AskUserQuestion holds only the decision. Prevention: rule in the standing block and contract, the refusal text says the triage waits for the first reply after the dialog, and a question gate refuses summary text about blocks, gates, process failures or receipts.

kit-bug-shape: cap:bug:process-failure-2026-12-17-pits-compression-clau:0fcdb0ef
first seen in pits-compression. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-18 03:17] (created) bug — Process failure 2026-12-17 (pits-compression): Claude opened the message carrying a questionnaire with a block-triage line about its own…
- [2026-12-18 03:17] (status) todo → doing
- [2026-12-18 03:39] (comment) @claude: Recorded as KIT-D204 (his words verbatim; amends KIT-D173 and KIT-D154). Prevention: new hooks/lib/question-summary-only (full comment #1 in ## Notes)
### comment #1 [2026-12-18 03:39] @claude
Recorded as KIT-D204 (his words verbatim; amends KIT-D173 and KIT-D154). Prevention: new hooks/lib/question-summary-only.mjs, check id question-summary-only. The live question gate refuses a call whose kept dry-run summary reports on the work; q gates question --draft refuses the draft summary the same way; the after-the-call audit reports text above the call that does so and files a process failure (never blocks the stop). A report is a sentence in the past tense about a refusal or block ('was refused', 'the gate blocked', 'before it reached you'), a first-person slip ('process slip', 'of mine'), the triage words (PROCESS FAILURE, KIT BUG, GATE TOO STRICT, block triage), a kit bug filed, or a commit sha beside a landing verb (committed, landed, pushed, published, merged); a choice about gates in the present tense and a sha cited as evidence pass. Wording: the triage footer says the triage goes in the next reply that carries no questionnaire; the questionnaire refusal's Resending line says 'and nothing else: no triage of this refusal, no note about it, no receipt' and ends with 'For a questionnaire refusal the triage goes in the first reply after the dialog'; hooks/README.md amended. Checked for item 4: no Stop check expects a triage line (blocks-hit reads subagent handbacks only); the brief audit counts only the summary's words; a resend with only the decision summary draws no report (tested). NOT done: the standing-rules block line (hooks/lib/rule-block.mjs, then agents/*.md) and the contract's questionnaire protocol (user-config/CLAUDE.global.md), and the q gates question printout (hooks/lib/gate-protocol.mjs): each file holds another writer's uncommitted edit (the realism rule at 21:04, the land-patch verb at 21:28), so they wait for that writer to land. Tests: question-summary-only 18/0 (new), question-brief-audit 23/0 (the real status-report replay now draws the summary-only report for its two landing receipts), question-gates-first-try 41/0, question-summary-kept 11/0, question-draft-store 11/0, question-shown-summary 9/0, block-triage 26/1 (the one failure names compat-core.mjs, untouched here).
- [2026-12-18 03:44] (landed) eb0d80d8 The message carrying a questionnaire holds only the decision: a summary that reports a refusal, a slip, a triage verdict
- [2026-12-18 03:50] (status) doing → review
