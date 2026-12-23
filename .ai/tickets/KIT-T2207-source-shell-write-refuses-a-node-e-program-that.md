---
id: KIT-T2207
title: source-shell-write refuses a node -e program that only fetches a public page and writes its text to a mktemp folder: the program held…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-23T19:40:30Z
updated: 2026-12-23T20:50:31Z
---

## Description
source-shell-write refuses a node -e program that only fetches a public page and writes its text to a mktemp folder: the program held regexes and .replace calls with greater-than signs, its write path came from process.argv (a shell variable under mktemp -d), and the gate reported ambiguous quoting with trigger '>' although no repo path was named. Hit 2026-12-23 from a marblequest session. Root cause to pin down: the inline program's own > characters are read as shell redirects, and an argv write path that resolves to the temp dir is not resolved. Related but different: KIT-T2024 (literal import), KIT-T2186 (unhelpful advice text)

kit-bug-shape: cap:bug:source-shell-write-refuses-a-node-e-program-that:e2e02943
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] The fetched-page text conversion in a mktemp folder passes; the same program writing a repo source path or an unresolved variable, or calling execSync, stays refused (source-shell-gate-inline-fetch test, 44 passed)

## Plan
1.

## Notes
Smallest refused form: node -e '"x".replace(/<(a)[\s\S]*?<\/\1>/g,"")'

Cause, three parts.
1. The reported message: hooks/lib/inert-spans.mjs inlineProgram tested RUNS_TEXT against the raw single-quoted program, so its regex opening with <( read as a process substitution. The program stayed unplaced and the blind write-word scan took its '>' as a redirect.
2. Next in line: givenWriteTrigger refused every write through process.argv[N]. hooks/lib/temp-argv-writes.mjs now proves one shape only: an && chain opening with name=$(mktemp -d), programs that cannot rebind a variable, one node -e, only fs, argument N inside that folder.
3. Beside curl, written-script-hits read the '>' signs inside the program as redirects. hooks/lib/redirect-targets.mjs now ignores a '>' inside the single-quoted program of a leading node -e or python -c that cannot reach a shell.

Left refused: the same write with no mktemp, with ; or a newline in place of &&, or with a write argument carrying a source extension such as .rs.
hooks/lib/written-script-hits.mjs was not edited (another writer holds it).

Tests: source-shell-gate-inline-fetch 44 passed; given-writes 15; shell-writes 19; the other source-shell-gate feed, inline, heredoc, script, quoted and inert tests and the shell-write-scan tests by name, no failure.

## History
- [2026-12-23 19:40] (created) bug — source-shell-write refuses a node -e program that only fetches a public page and writes its text to a mktemp folder: the program held…
- [2026-12-23 20:49] (comment) criterion added: The fetched-page text conversion in a mktemp folder passes; the same program writing a repo source path or an unresolved variable, or calling execSync, stays refused (source-shell-gate-inline-fetch test, 44 passed)
- [2026-12-23 20:50] (comment) ticked: The fetched-page text conversion in a mktemp folder passes; the same program writing a repo source path or an unresolved variable, or calling execSync, stays refused (source-shell-gate-inline-fetch test, 44 passed)
- [2026-12-23 20:50] (status) todo → review
- [2026-12-23 20:52] (landed) c38c9a57 source-shell-write passes a page-to-text node -e program that writes only inside its own mktemp folder (implements KIT-T
