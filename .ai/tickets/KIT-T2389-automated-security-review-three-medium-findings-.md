---
id: KIT-T2389
title: Automated security review, three medium findings in rust/crates/tree-changes, held for sign-in, no code until then.
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T04:55:26Z
updated: 2026-12-26T05:00:27Z
---

## Description
Automated security review, three medium findings in rust/crates/tree-changes, held for sign-in, no code until then. ROOT CAUSE: the reader that works out which files a shell command changes expands variables unlike the shell does. (1) leads.rs: an unquoted variable holding spaces or glob characters is put back as one word, so C='rm src/cat'; $C is not seen as rm. (2) variables.rs: T+=, T[0]= and read T<<<x do not mark T as changed. (3) variables.rs: the command-substitution test looks for text the splitter has already replaced, so it never matches. Suggested tests: each of those four shapes reads as Unlisted.

kit-bug-shape: cap:bug:automated-security-review-three-medium-findings-:a6ce9732
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Correction, 2026-12-25: not held. The hold covers only the inert-code check and the land-patch command; tree-changes is neither, so RDG-D178 applies (raised to Chris in plain words, fixed at once). Introduced by 6a73352c. Goes to the standing kit agent ad09a652796b0945e, before its publish. First round for this code.

Fixed in 1cfe1282 before any publish of 6a73352c. Only a node script path is read through a variable; a command word never is. Tests: tree-changes leads::a_variable_the_line_does_not_surely_hold_is_compared (16 shapes), the KIT-T2388 case still passes.

## History
- [2026-12-26 04:55] (created) bug — Automated security review, three medium findings in rust/crates/tree-changes, held for sign-in, no code until then.
- [2026-12-26 05:00] (status) todo → review
