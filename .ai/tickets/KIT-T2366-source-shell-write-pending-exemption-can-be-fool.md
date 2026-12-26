---
id: KIT-T2366
title: source-shell-write pending exemption can be fooled (security review of kit-store frameworks/hand_writes/pending.rs, 2026-12-26): (1) a…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-26T01:55:11Z
updated: 2026-12-26T02:25:48Z
---

## Description
source-shell-write pending exemption can be fooled (security review of kit-store frameworks/hand_writes/pending.rs, 2026-12-26): (1) a path is cleared by mtime/created, which a writer can backdate, when no snapshot can be compared; (2) the worktree bytes are judged while the commit takes the index bytes

kit-bug-shape: cap:bug:source-shell-write-pending-exemption-can-be-fool:f79a8c8e
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Second security review, 2026-12-26, four more findings of one cause (the bytes judged are not always the bytes committed): pending.rs releases a flagged path without comparing the index; pending.rs drops a path whose working file is gone although a staged blob exists; records.rs returns early for a commit whose form is unknown; gate.rs counts any git add in the command, even one after the commit or a dry run. One rule covers them: a mark is released only when the bytes the commit will take are read and match the judged write; anything unknown or unreadable stays held.

2026-12-26, fourth review: four more gaps from reading the commit command. Decided by the road-generator main thread: the command's form stops mattering; a marked path passes only when staged blob and working file both match the judged write, errors refuse. Last change to this check; a further finding goes to the main thread first.

Done in 0de200f7 then a7dcce4e (published a7dcce4e). The add-in-command credit is removed (sure.rs deleted). A marked path in a commit of the index is judged by the blob staged now (differs, missing, unreadable: held); a sole commit by path or -a reads the working file; a second or hidden commit has both judged; assume-unchanged and skip-worktree entries are held, listed or not. Tests: kit-store hand_writes 9, hook-commit-gate held_index 4, lib 9, folders/embeds/chain/forms/parity/git_fails, unjudged 5. Per the coordinator, a further hole in what remains is reported before more code.

Fifth review's closed correction, published d2d19e2f: (1) the exception is an allowlist that must match the whole command - bash only, one git commit, only -q/--quiet/-m/--message/-F/--file spelled so with a literal value before '--', then bare relative paths to existing files under the root; anything else holds every marked path (closes the root-by-absolute-path emptying, folders, abbreviations, PowerShell). (2) changed_paths lists assume-unchanged and skip-worktree entries again; an unreadable index refuses. Tests: held_index 9, lib 10, forms, chain, folders, embeds, parity, git_fails, unjudged 5. A sixth review's findings go to a new ticket and the coordinator, not into code.

Fourth review, published a0e23cd6 (note added late; it replaces the third-review design above, where a sole commit by path read the working file): the hold starts from the marked paths; staged blob and working file must both be the judged write; an unreadable index refuses. The fifth-review note above (d2d19e2f) narrows the plain-commit exception. Open cost and gaps, reported to the coordinator, no code: an Edit after shell bytes were staged clears the mark; 'cd x && git commit' and 'git -C' never get the exception; marks are per session, so one agent's unreleasable mark holds every other agent's commit that is not the plain form.

## History
- [2026-12-26 01:55] (created) bug — source-shell-write pending exemption can be fooled (security review of kit-store frameworks/hand_writes/pending.rs, 2026-12-26): (1) a…
- [2026-12-26 02:08] (landed) 0de200f7 A hand-write mark is released only by the bytes the commit takes (implements KIT-T2366)
- [2026-12-26 02:23] (landed) a7dcce4e No add in the command stands for a marked path's staged bytes (implements KIT-T2366)
- [2026-12-26 02:25] (status) todo → review
- [2026-12-26 02:37] (landed) a0e23cd6 The hand-write hold starts from the marked paths, not from the commit's form (implements KIT-T2366)
- [2026-12-26 02:44] (landed) d2d19e2f The plain-commit exception is an allowlist of one command form (implements KIT-T2366)
