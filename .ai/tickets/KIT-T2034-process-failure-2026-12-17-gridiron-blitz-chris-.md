---
id: KIT-T2034
title: Process failure 2026-12-17 gridiron-blitz: Chris received a questionnaire (car kit + parked experiments) 'without a summary' although ~170…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T19:31:42Z
updated: 2026-12-17T19:31:42Z
---

## Description
Process failure 2026-12-17 gridiron-blitz: Chris received a questionnaire (car kit + parked experiments) 'without a summary' although ~170 words of summary were written above the call in the same message; per KIT-T1747 Claude Code can store pre-call prose as a short narration, so he saw none. The experiments question also named the four experiments only by example. Chris: 'THis questionnaire came without a summary and that is too fucking vague. Process fucking failure. Questinnaires NEVER COME WIHTOUT A FUCKING SUMMARY.' Root cause: the summary rides only in pre-call prose the harness may rewrite; the guarantee must be inside what he sees (the dialog's own text) or a stored reply. Prevention needed in the question gates.

kit-bug-shape: cap:bug:process-failure-2026-12-17-gridiron-blitz-chris-:786440c0
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] A questionnaire with no kept dry-run summary of 40+ words is refused with the fix line; one rewrite of the saved draft passes

## Plan
1.

## Notes
Root cause: the summary rode only in pre-call prose that Claude Code may store as a narration copy; the failed call had no kept dry-run summary, so the hook had nothing to show. Fix: the PreToolUse question-gates run refuses (check question-summary-kept) a call whose questions have no kept dry-run summary of 40+ words, fix line "add a summary field to the draft and dry-run it"; fails open when no private folder exists, for an empty questionnaire, or where excluded. The refused-draft flow still lets one rewrite pass: the saved draft holds a summary slot; writing the summary into it, the dry run PASS (keeps it) and the resend with the same questions passes every check (tested end to end). q gates question lists the requirement. FLAG FOR THE MAIN THREAD: Chris may want to amend the narration-only summary decision; this change leaves it as is (the after-the-call audit still accepts a narration copy over a standalone dialog, question-audit narrationAccepted). Note: question-shown-summary was red before this change (stale since 4ca367ee, the audit accepts a narration copy over a dialog that stands alone); its three cases now use a dialog that cannot stand alone. block-triage is red on compat-core.mjs (no triage footer), not from this change; not fixed here. Tests: question-summary-kept 11, question-gates-first-try 41, question-shown-summary 9, question-summary-delivery 11, gate-protocol 68.

## History
- [2026-12-17 19:31] (created) bug — Process failure 2026-12-17 gridiron-blitz: Chris received a questionnaire (car kit + parked experiments) 'without a summary' although ~170…
- [2026-12-17 22:31] (comment) criterion added: A questionnaire with no kept dry-run summary of 40+ words is refused with the fix line; one rewrite of the saved draft passes
- [2026-12-17 22:31] (comment) ticked: A questionnaire with no kept dry-run summary of 40+ words is refused with the fix line; one rewrite of the saved draft passes
