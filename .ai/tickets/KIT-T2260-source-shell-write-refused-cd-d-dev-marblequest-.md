---
id: KIT-T2260
title: source-shell-write refused 'cd /d/dev/marblequest/rapid-game && bash rust/target/rg-t448/render.sh': a command that only runs an existing…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-24T14:42:10Z
updated: 2026-12-24T15:53:49Z
---

## Description
source-shell-write refused 'cd /d/dev/marblequest/rapid-game && bash rust/target/rg-t448/render.sh': a command that only runs an existing script under target/, with nothing writing, copying or moving it, was judged as maybe writing that script. The same script run as one bash call with a single-quoted absolute path and no cd passed. Root cause to find: the script path after a relative cd is treated as a write target.

kit-bug-shape: cap:bug:source-shell-write-refused-cd-d-dev-marblequest-:b20147bb
first seen in GrooveGrid. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause: hooks/lib/script-written-earlier.mjs judged the cd segment's folder, which holds the script, as a possible write of it; the relative path was not the trigger. Fix (commit c5517eb5, runtime c5517eb5 published): the literal, existing-directory cds that open a command touch nothing; a cd in a subshell, branch, pipe, behind another command, or into a variable stays judged. The file is outside the brief's declared paths; hand-write-detect.mjs needed no change. Tests: shell-script 115 passed; script-earlier, script-run 19, written-script 50, script-comments 31, script-loop 30, exported-script, store-shell-gate 82 all pass.

Review follow-up (commit 03840b2f, runtime 03840b2f): only a segment whose whole text is the cd is exempt; shell-script test 118 passed, also from the published runtime folder; 'cd /d/dev/claude-kit && bash target/kit-t2260-quiet.sh' ran unrefused.

## History
- [2026-12-24 14:42] (created) bug — source-shell-write refused 'cd /d/dev/marblequest/rapid-game && bash rust/target/rg-t448/render.sh': a command that only runs an existing…
- [2026-12-24 15:52] (landed) c5517eb5 A cd that opens a command is not counted as a write of the script run after it (implements KIT-T2260; node hooks/source-
- [2026-12-24 15:53] (status) todo → review
- [2026-12-24 16:02] (landed) 03840b2f Only a segment that is the cd alone counts as an opening cd (implements KIT-T2260; node hooks/source-shell-gate-shell-sc
