---
id: KIT-T2571
title: checkout-holder: the refusal of an earlier batch lapses (30 s) in the middle of a new message, so its first three edits were refused and…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T15:53:14Z
updated: 2026-12-29T16:08:58Z
---

## Description
checkout-holder: the refusal of an earlier batch lapses (30 s) in the middle of a new message, so its first three edits were refused and the following ones landed: the crate was left without its new mod line. A lapse must be decided once per message. Seen 2026-12-29 15:44Z-15:49Z, crates/marblequest/src/world/isles/mod.rs

kit-bug-shape: cap:bug:checkout-holder-the-refusal-of-an-earlier-batch-:0a7528a9
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Cause, from the agent transcript and the message-refusals records: the version serving (79373247, current 15:26Z-15:52Z) had the message rule, and the transcript lookup was not at fault (97 KB from the judged call to the last call of its message, tail 4 MiB). A third gap: the build refused message one at 15:44:12Z and marked that message; message two's first three edits (15:44:36-38Z) were refused by the 30 s refusal still standing, which did not mark message two, so its edits from 15:44:55Z landed. Fix: a refusal by a standing batch refusal holds back the rest of its own message, with that refusal's scope (hook-holder-beat). Test: tests/one_message.rs a_refusal_left_from_an_earlier_message_holds_the_whole_of_the_next_one, failed before at the edit past the lapse. Passed: one_message 7, batch_over 2, wait 15, running_build 10, port 4, removal 9, one_writer 3, refusal_budget 1; cargo check -p hook-holder-beat --lib clean.

Not fixed live by 8372585a alone: the mark depended on the transcript holding the judged call, which it does not yet when a refusal is immediate. Fixed with KIT-T2572.

NOT YET SEEN LIVE (2026-12-29 16:39Z): since 5d97717c went live (16:31Z) the transcripts hold no immediate refusal with follow-up edits of the same crate in its message. The same search finds the six earlier cases, two of them with edits that landed. Stays in review until one is seen with every follow-up refused.

## History
- [2026-12-29 15:53] (created) bug — checkout-holder: the refusal of an earlier batch lapses (30 s) in the middle of a new message, so its first three edits were refused and…
- [2026-12-29 16:08] (status) todo → review
- [2026-12-29 16:09] (landed) 8372585a Hold the rest of a message refused by a standing batch refusal (implements KIT-T2571)
