---
id: KIT-T2152
title: move-lines of a whole file leaves an empty tracked source that no tool may delete: git rm refuses (local modifications), git rm -f, git…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-22T11:54:27Z
updated: 2026-12-22T16:31:53Z
---

## Description
move-lines of a whole file leaves an empty tracked source that no tool may delete: git rm refuses (local modifications), git rm -f, git restore and rm are refused by source-shell-write (the file is judged another writer's although move-lines wrote it for this session), and restore-tree --back refuses the emptied bytes. Root cause: move-lines does not record its writes in this caller's ledger and has no remove-when-empty option. Also restore-tree --back in a repo with a submodule runs git cat-file on the submodule commit in the parent and prints fatal: bad file, then lists the submodule as a staged change it would discard.

kit-bug-shape: cap:bug:move-lines-of-a-whole-file-leaves-an-empty-track:0311b55e
first seen in road-generator. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Fixed. Causes: (1) move-lines entered its files in the accepted-writes ledger as writer 'move-lines|', which shell-writes read as another writer's tool, so no file it wrote joined the session and every delete judgement answered other-writer; (2) it entered them under the cwd's git root, not the file's; (3) restore-tree's staged check ran git ls-files with an empty path list, which lists the whole index, gitlinks included. Fix: hooks/lib/move-lines-writes.mjs (caller credit per file repo; ownership only when the source was absent, at HEAD or the caller's own), move-lines --remove-empty (default keeps the empty file), restore-tree empty-list return and gitlink skip. Tests: shell-writes-move-lines 22, restore-tree 34, move-lines 63. A move in a compound command with anything but cd or other move-lines calls gets no credit.

Follow-up, automated security review (medium), verified as real: ownership was judged before the call and the file credited afterwards on move-lines' output hash alone, so another writer's edit landing between the check and the move was credited to the caller. Fixed: move-lines records the hash of what it read in each file; the hook keeps each file's pre-check hash and credits only when reads chain back to it (an earlier move of the same call may sit between); any one file of the call differing credits none. Also fixed with it: a source holding another writer's edit was still credited for commit; a piped, redirected or cd-led call got no ownership. Race controls in hooks/shell-writes-move-lines.test.mjs failed before the fix (7) and pass after. A submodule path in restore-tree is skipped in the staged check.

Second review round (3 medium), all verified as real and fixed, each with a control that failed first. (1) Ledger entries were matched by path and time: move-lines now enters the move and a run id, and a call is credited only for one plainly parsed move with exactly one matching entry per file, all from one run. Two moves in one command are no longer credited. (2) Withheld removals compared case-sensitively: paths are canonicalised before the call and compared without case. (3) An unparsed or wrapped command returned no calls and the removal was still credited: any path a move removed since the call began, not proven the caller's, is withheld, read from the ledger whatever the command looks like. Residual: if the caller's own move writes nothing and another session runs the identical move (same files, ranges, flags, same prior content) inside the window, its result is credited to the caller.

Design replaced (third review round, 2 medium, both real: a withheld move was credited through a staged rename destination; withheld removals depended on the ledger alone). The before/after reconciliation, withheld lists and ledger matching are gone. move-lines now judges on the bytes it reads: claimable = equal to HEAD, or accounted for by this session's tool writes or earlier moves; it removes an emptied source only then, checks every file again before writing, and records per file the hash read, the hash written and which writers may claim it. The hook credits exactly those records, filtered to the calling agent; a command holding a move-lines call gets no tree-window or removal credit at all. No record, no credit. Earlier controls kept and passing, plus one per new finding. Residuals: the agent id does not reach a shell command, so the verb removes on session-level account, and two agents of one session running move-lines in overlapping calls can be credited each other's committed-content files; a wrapper script that does not show move-lines in the command line gets the ordinary time-window commit credit but no ownership; with the state folder redirected, a wrapped call still gets the ordinary time-window commit credit every shell write gets.

CREDIT WITHDRAWN (coordinator ruling after the fourth automated security review). Why: move-lines runs as an ordinary process and cannot prove who called it, so ownership it grants or records cannot be made sound by more patches. Removed: --remove-empty, the move ledger, the claims module, the hook-side crediting and their test; shell-writes, the delete judgement and the accepted-writes ledger are as at f87ee8f0. The commits 23d8f5c0, 004dd487, 0fc526f9 and 1ea92295 stay in history, superseded. All review findings, every one medium. Round 1: (a) ownership judged before the call, file credited after on the verb's output hash alone, so an edit landing between was credited. Round 2: (b) ledger entries matched by path and time, so another session's run could be credited; (c) withheld removals compared case-sensitively; (d) an unparsed or wrapped command returned no calls and the removal was still credited. Round 3: (e) a withheld move credited through the destination of a staged rename (git add -A); (f) withheld list depended on the ledger alone, failing open on a missing entry or a redirected state folder. Round 4: (g) ownership laundered through an earlier shell edit; (h) the result hashed after the write rather than the bytes written; (i) session identity taken from the environment; (j) a sibling agent's file removable; (k) one agent's record credited to another. STILL OPEN, the original problem: a file move-lines empties is awkward to remove (the move's files are not credited to the caller, so git rm -f and git restore are refused as another writer's; the workaround is to commit it empty, then git rm, with a commit-foreign tag). No new design is to be started for it under this ticket without Chris. Kept: move-lines prints that the source is empty and left in place; restore-tree no longer reads the whole index when it has nothing to reset and skips submodule entries (independent of the credit code).

## History
- [2026-12-22 11:54] (created) bug — move-lines of a whole file leaves an empty tracked source that no tool may delete: git rm refuses (local modifications), git rm -f, git…
- [2026-12-22 15:29] (status) todo → review
- [2026-12-22 15:30] (landed) 23d8f5c0 move-lines: what a move wrote is the calling session's in every repo it touched, --remove-empty deletes an emptied sourc
- [2026-12-22 15:58] (landed) 004dd487 move-lines credit: only a move that read what was judged is the caller's, and piped or cd-led calls are credited (implem
- [2026-12-22 16:11] (landed) 0fc526f9 move-lines credit fails closed: one parsed move, one ledger entry per file, and an unproven removal is nobody's (impleme
- [2026-12-22 16:23] (landed) 1ea92295 move-lines decides ownership as it acts, and the hooks credit only what it recorded (implements KIT-T2152)
- [2026-12-22 16:31] (status) review → todo
- [2026-12-22 16:31] (comment) remaining after 4 landed commit(s): An emptied file is awkward to remove: move-lines credits no ownership, so git rm -f and git restore of the emptied source are refused. No new design without Chris.
- [2026-12-22 16:32] (landed) 1e3cac23 Withdraw move-lines ownership credit and --remove-empty: the verb cannot prove who called it (implements KIT-T2152)
- [2026-12-22 16:32] (landed) 703eb690 ticket history: the move-lines credit withdrawal landed (implements KIT-T2152)
