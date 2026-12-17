---
id: KIT-T2046
title: orientation SESSION.md block prints the file's first 6 lines, which in a project started from the kit template are the fixed heading text…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T20:58:46Z
updated: 2026-12-17T21:15:27Z
---

## Description
orientation SESSION.md block prints the file's first 6 lines, which in a project started from the kit template are the fixed heading text (Working memory for the active task...), so a resumed session sees none of the dated state lines t session writes below the first ## heading; pits-compression shows 4 heading lines and no state

kit-bug-shape: cap:bug:orientation-session-md-block-prints-the-file-s-f:d41148ba
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-12-17 20:58] (created) bug — orientation SESSION.md block prints the file's first 6 lines, which in a project started from the kit template are the fixed heading text…
- [2026-12-17 21:12] (status) todo → doing
- [2026-12-17 21:12] (comment) @claude: Cause: sessionSection printed head(SESSION.md, 6); a SESSION.md started from project-template/.ai/SESSION.md opens with  (full comment #1 in ## Notes)
### comment #1 [2026-12-17 21:12] @claude
Cause: sessionSection printed head(SESSION.md, 6); a SESSION.md started from project-template/.ai/SESSION.md opens with its fixed heading, and t session writes the dated state lines below the first ## heading, so the gist was all heading. Fix: sessionGist skips blank lines and every line of the kit template (heading, section titles, placeholders) and shows up to 6 state lines, each clipped to 120 chars, within the bytes the template's first 6 lines take (265). pits-compression now shows the two newest dated entries (245 bytes, was 265 of heading) plus the pointer; refitting the same pits text with the old and the new gist changes no other block (fitted 9,134 bytes).
- [2026-12-17 21:13] (landed) 45a23167 orientation SESSION.md block shows the state lines, not the kit template's fixed heading, in no more bytes (implements K
- [2026-12-17 21:15] (status) doing → review
- [2026-12-17 21:15] (landed) 68176732 KIT-T2042, KIT-T2046 to review (implements KIT-T2042, KIT-T2046)
- [2026-12-17 21:26] (comment) @claude: Follow-up: the first version bounded every SESSION.md to the template's 265 bytes at 120-char lines, so files with no te (full comment #2 in ## Notes)
### comment #2 [2026-12-17 21:26] @claude
Follow-up: the first version bounded every SESSION.md to the template's 265 bytes at 120-char lines, so files with no template heading lost state (census over 23 registered projects: road-generator 1,393 to 162 bytes, marblequest 1,212 to 144, pixelvision 1,289 to 164). Now each file's gist is bounded by its own first 6 lines (clipped at 360 chars as before) and the last shown line is clipped to the bytes left (left out under 60). Census: all 9 files with no template heading show the same lines as before (1 to 2 bytes less, blank lines dropped); the 14 template-started files show 1 to 4 state lines in no more bytes than before. pits-compression: newest entry whole plus the next clipped, 265 of 265 bytes. Same pits text fitted with the old and the new gist and the real pointer: 15,152 unfitted and 9,033 fitted both ways, every block but SESSION.md the same.
