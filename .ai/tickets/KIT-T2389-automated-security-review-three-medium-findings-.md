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

Second round, 2026-12-25 23:42: the review of 1c1487ce finds one more gap in rust/crates/tree-changes/src/segments.rs, not published. A dollar inside single quotes is kept as a marker character; when the quoted text is itself run as a command (bash -c '...', builds --run '...'), the marker is not turned back into a dollar, so a command substitution in it is not seen and reads as harmless. Fix: turn the marker back before word_kind reads the inner text. Goes to the standing kit agent ad09a652796b0945e.

Third round, 2026-12-25: two findings in rust/crates/tree-changes/src/leads.rs. (1) One list of value flags serves every shell, so bash -ex fix.sh -c 'echo' reads -ex as PowerShell's flag that takes a value and misses that bash runs fix.sh. (2) HOME and USERPROFILE are taken as plain folders even when the same line reassigns them. Direction to the kit agent: stop listing dangers; the inner text of a shell call is read only in a short list of exact forms, everything else is Unlisted.

Fourth round, 2026-12-26: three findings, all from the folder-variable exemption (variables.rs, leads.rs): a name set through export/read/printf -v with a computed name; the builds branch and PowerShell's case; startup files through -l, BASH_ENV, ENV, ZDOTDIR. Direction to the kit agent: remove the exemption. Inner text of a shell call or builds --run is read only when it holds no variable at all and the outer line sets none; -l, --login and -lc are Unlisted.

fd32f775: text read again (shell -c, builds --run) takes no variable or computed part and needs a line that sets none; -l, --login, -lc unlisted. Count over 40606 shell commands of the last 36 h of transcripts, against the live reader fe6073dc: 780 newly unlisted (715 builds --run, 63 shell calls), none no longer; unlisted 9643 to 10423. Most builds --run cases are the kit's own prefix (export CLAUDE_KIT_BUILD_WRITER=...; export PATH=...; builds --run ...), listed here rather than excepted. Effect: the tree is compared before and after; a refusal and a commit hold only when a source file changed during the call. Snapshot cost not measured. Outside text read again, node of a path under HOME on a line that reassigns HOME still reads as a kit script, as before this reader work. Not published: waits on a review of fd32f775.

Fifth round, 2026-12-26 00:27: three findings on leads.rs: a node script path through a variable the line can set (a test case for it was deleted); PowerShell $env: set inside a block; xargs with a placeholder. Direction to the kit agent: stop re-reading text inside a shell call or builds --run altogether, all Unlisted, unless the measured count of ordinary commands forbids it; anything behind xargs is Unlisted; a variable in a script path only when the line's single assignment is a literal path.

Sixth round, 2026-12-26 00:56: four findings on leads.rs, all on which node scripts are trusted (test shortcut before the build-status guard, sibling runners, unexpanded arguments, ~ and folder names not expanded). Direction: a short allowlist of exact kit scripts that run no caller-given command, literal arguments only, home expanded to the real folder first; everything else Unlisted. Then publish even if a later review finds more, since the live version is weaker; later findings go to the next publish.

f9358471: no script handed on is read (shell -c, builds --run), xargs unlisted, a script path is literal or one variable from the assignment just before it, PowerShell with $env: or an assignment is not clean. Count over 40606 commands against the live reader: 1152 newly unlisted (818 detached runs, 129 xargs, 135 node), none no longer; unlisted 9643 to 10795. Effect: a before and after comparison; refusal and commit hold only when a source file changed during the call. Comparison cost in time not measured: the machine was running the game's builds. Not published.

## History
- [2026-12-26 04:55] (created) bug — Automated security review, three medium findings in rust/crates/tree-changes, held for sign-in, no code until then.
- [2026-12-26 05:00] (status) todo → review
- [2026-12-26 05:40] (landed) 1c1487ce A literal dollar is no variable, and each broker is read once per hook run (implements KIT-T2389, KIT-T2390)
- [2026-12-26 06:05] (landed) 328a52a3 A shell call's script is read only in one exact form (implements KIT-T2389)
- [2026-12-26 06:25] (landed) fd32f775 Text read again takes no variable at all, folder variables included (implements KIT-T2389)
- [2026-12-26 06:50] (landed) f9358471 No script handed on is read; a script path is literal or one variable just before it (implements KIT-T2389)
