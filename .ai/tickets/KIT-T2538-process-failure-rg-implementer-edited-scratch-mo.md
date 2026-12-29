---
id: KIT-T2538
title: process failure: rg-implementer edited scratch model scripts under target/ with sed -i and a python script, and searched with grep;…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T06:49:44Z
updated: 2026-12-29T06:49:44Z
---

## Description
process failure: rg-implementer edited scratch model scripts under target/ with sed -i and a python script, and searched with grep; source-shell-write let the first ones through (sed -i via an unquoted f= variable, python -I edit.py written by heredoc) and only refused a later sed. Prevention wanted: the gate resolves the variable and the script's writes the same way, first time

kit-bug-shape: cap:bug:process-failure-rg-implementer-edited-scratch-mo:7d29033a
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Checked 2026-12-29 against the agent's transcript and the gate: NOT A GAP, a scratch folder under target/ is meant to be free for shell writes. kit-shell/src/source_path.rs counts nothing under target, node_modules, dist, build or .git as hand-authored source, so `sed -i` on target/tilt-lord/shoot.sh (06:47:56Z) and `cat > edit.py` plus the script's writes to target/tilt-lord/base/... (06:48:29Z) are not judged. The later refusal (06:49:35Z) was not the write check catching the same act: it was the text-search check, for the `grep -n` in that command on a named file. The shipped files were not the target of any of these (each path is under target/tilt-lord/). The implementer definition still says to change a scratch copy with Edit or Write; that is guidance, and no gate enforces it under target/.

## History
- [2026-12-29 06:49] (created) bug — process failure: rg-implementer edited scratch model scripts under target/ with sed -i and a python script, and searched with grep;…
