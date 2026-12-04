---
id: KIT-T1741
title: Questionnaire summary unseen by maintainer: the plain summary (KIT-D153) written as reply text directly above AskUserQuestion was not visibl
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-03T21:36:45Z
updated: 2026-12-03T21:36:45Z
---

## Description
Questionnaire summary unseen by maintainer: the plain summary (KIT-D153) written as reply text directly above AskUserQuestion was not visible to Chris when the dialog opened (GrooveGrid 2026-12-03, ensembles 'Save as ensemble' question; a 190-word summary sat directly above the call). Chris: 'NO fucking idea what you mean. Maybe because there's NO FUCKING SUMMARY ABOVE THE FUCKING QUESTIONNAIRE.' Root cause: the protocol relies on reply text in the same message as the call, but the AskUserQuestion tool description warns 'The user may see only the question dialog: tool results and text you wrote earlier in this turn may not be on their screen while it is open'. The protocol forbids the one place he does see (the question and option descriptions), so a question that needs context reaches him bare. Needs a prevention: e.g. each option description must stand alone (what it does, its effect on a named example), and/or the questionnaire gate requires question text to define its terms of art, so the dialog is self-sufficient even if the summary is not on screen.

kit-bug-shape: cap:bug:questionnaire-summary-unseen-by-maintainer-the-p:3f2a3fdb
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Diagnosis (no gate changed; needs a maintainer ruling). Transcript C:/Users/Chris Sparks/.claude/projects/D--dev-GrooveGrid/9656d013-8b96-4093-9452-dfc28c6892f9.jsonl. Line 186: a ~190-word reply-text summary above the FIRST ensemble questionnaire (Applies to / Source, line 187); he answered it cleanly (line 196). Lines 403-405: the SECOND questionnaire (Chair / Save, line 405) had NO text block above it, only one narration block (thinking, thinkingDisplay=updates, staysIfReplyIsCut=true) of 361 characters (~60 words): a status line written after the harness silent_turn_reminder (line 397) that names the two questions but explains neither option. Whether a longer original stood behind that platform copy is not checked (not recoverable; KIT-T1467). The after-the-call audit passed it: narration-only prose is judged at BRIEF_MIN_NARRATION_WORDS=20 (hooks/lib/question-brief.mjs:13) and only word count is judged (KIT-D153 point 3); it emitted only the terms advisory (noise: enters, holds, recommended, line-up, keeps, leans). So the ticket's root cause (the harness hides reply text above the dialog) is not supported: reply text above the first dialog reached him. Census (scratch script, every AskUserQuestion in the GrooveGrid, road-generator, dirt-empire and claude-kit transcripts since 2026-11-21T16:00, after RDG-D145): 144 questionnaires; 55 reply text above, 88 narration only (61%), 1 none; 72 narration-only and 49 text answered. Answers judged by hand: both 'no summary' complaints (this one, and road-generator 'There's no summary with a fucking crate shape ... PROCESS FAILURE') came after narration-only summaries; reply-text summaries drew complaints about content ('your summary sucks', 'explain this better'), never 'no summary'. Dialog size does not separate them: clean narration-only questions median 10.5 words, descriptions 15.3; the Save dialog 11.5 and 18.0. Census limits: any thinking block with text counts as narration and every user entry cuts, where the kit reader (hooks/lib/turn-text.mjs) uses the narration signature and skips notices. Options for the ruling: (A) refuse a commentary-only summary after the call and make the session re-ask with reply text (about 61% re-asked on current habits; whether a session can always choose reply text over commentary is not checked; the first bare dialog still reaches him); (B) a pre-call check that the dialog carries its own meaning (the only thing that acts before he sees it; collides with RDG-D145 'the summary does not go into the questionnaire'; dialog length does not separate the failures); (C) a protocol sentence only (no enforcement). Not landed: a narration-only fail (would re-ask ~61%, the false-block loop KIT-D153 point 3 forbids without his ruling).
Built after Chris ruled (KIT-D182: his questionnaire pick 'Check before asking' plus 'I don't even know why the fuck you have to ask' and 'Or why it wasn't throwing a process failure already'). Prevention: hooks/question-standalone-gate.mjs + hooks/lib/question-standalone.mjs (check id question-standalone, run by question-gates and the --draft dry run): a question line of 6+ plain words that does not point at the summary; each option description of 6+ words with a concrete example (number, quoted name, named thing, or for example / such as / like / including), never 'see above', 'the summary' or 'Option A'. The real Chair / Save questionnaire is the red fixture. Detection: why no process failure was raised: (1) the audit judged a commentary-only summary at a 20-word bar, so the 60-word status line passed; (2) the audit never filed anything, it only reported. Now a commentary-only summary fails at any length (hooks/lib/question-brief.mjs) and every failing audit is filed through fileProcessFailure (one ticket per session) with the filing named in the report (hooks/question-brief-audit.mjs). Protocol text: user-config/CLAUDE.global.md questionnaire protocol, commands/decide.md, hooks/README.md, q gates question. Not done: the standing-rules block line; the block is at 3681 of its 3700-character test cap and the cap raise was refused by the permission classifier, so adding a line needs Chris's word on raising the cap or on which existing line to compress. Tests: question-standalone-gate 25, question-brief-narration 24, question-brief-audit, -turn, -blocked, question-bundle-gate, question-gates-first-try, question-draft-store, question-wait-gate, question-dry-run-nudge, speaker-names-gate, gate-protocol, block-triage, plugin-drift, plugin-compat all pass.
Amended by KIT-T1747: the line-404 status-line reading is not supported. A live probe in this harness wrote about 157 and about 140 words of reply text above a tool call; both were stored as narration rewrites (20 and 63 words) that read like status lines. So the Chair / Save narration may be a shortened summary; the stored copy cannot tell. What holds: Chris saw only that copy.

## History
- [2026-12-03 21:36] (created) bug — Questionnaire summary unseen by maintainer: the plain summary (KIT-D153) written as reply text directly above AskUserQuestion was not visibl
