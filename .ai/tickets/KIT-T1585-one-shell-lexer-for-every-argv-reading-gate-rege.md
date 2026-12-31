---
id: KIT-T1585
title: one shell lexer for every argv-reading gate: regex tokenizers shellArgs/shellTokens/commandTokens/cdTarget/toPath still read argv in kit-led
type: feature
status: todo
priority: medium
milestone:
labels: [kit-feature]
links: []
files: []
supersedes:
superseded_by:
created: 2026-11-25T20:48:20Z
updated: 2026-11-25T20:48:20Z
---

## Description
one shell lexer for every argv-reading gate: regex tokenizers shellArgs/shellTokens/commandTokens/cdTarget/toPath still read argv in kit-led.mjs, lead-command-walk.mjs (commandTokens, commandRuns), claims-release-match, shell-variables, copy-variable, move-lines-call, restore-tree-call, search-shape, shell-cwd, inert-command, query-gate; convert to lexer words() and pin each with the bash differential table (hooks/lexer-argv.fixture.json)

kit-bug-shape: cap:feature:one-shell-lexer-for-every-argv-reading-gate-rege:70eb25cc
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
One more shape of a quote inside a substitution, 2026-12-31: check source-discovery refused  t notes ID "$(python -c "print(open('file').read())")"  as ambiguous quoting. Bash starts new quoting inside $( ), so the line is plain. The refusal comes from the reading every gate shares (kit_shell shell_segments, segments().ambiguous()), not from that check, and to read it right there changes what every gate lets through. Not small and it can loosen, so it is not fixed here; same root as KIT-T1618. Way out until then: put the text in single quotes, or one level of quotes in the substitution.

## History
- [2026-11-25 20:48] (created) feature — one shell lexer for every argv-reading gate: regex tokenizers shellArgs/shellTokens/commandTokens/cdTarget/toPath still read argv in kit-led
