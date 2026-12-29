---
id: KIT-T2564
title: Process failure (marblequest, rg-implementer a851f16a, 2026-12-29 11:50Z): a rename sent as several edits in one message, old constant…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-29T11:56:03Z
updated: 2026-12-29T11:56:03Z
---

## Description
Process failure (marblequest, rg-implementer a851f16a, 2026-12-29 11:50Z): a rename sent as several edits in one message, old constant removed in the first. removed-in-use refused that first edit but let the later edits of the same batch through, so the crate was left broken about a minute for every writer. Root cause: writer removed before moving users; and removed-in-use does not hold back the rest of the batch as checkout-holder does (KIT-T1281). Prevention wanted: after a removed-in-use refusal refuse the later edits of that batch to the same crate.

kit-bug-shape: cap:bug:process-failure-marblequest-rg-implementer-a851f:f390d92d
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
Second instance, 2026-12-29 12:20-12:23Z: after a checkout-holder refusal the 30 s batch lapse ran out in the MIDDLE of the resent batch, so edits 1 and 2 (constants, import) were refused and edits 3 onward (their users) landed; crate broken about 2 min. The lapse must be decided per message, not per edit.

The check judged each edit alone: a hook is handed one call, and the in-use refusal left no record, so the edits behind it in the same message landed. The second case in these notes is the other refusal (a build holding the file): its record lapsed after 30 s while the message was still being sent.

Now both refusals are recorded against the id of the assistant message that sent the call (read from the writer's transcript by the call's tool_use_id), and every later edit, removal or move of that crate from the SAME message is refused, however long the message takes. The next message starts clean, so the corrected order goes through at once. What the in-use check refuses is unchanged. Tests: rust/crates/hook-holder-beat/tests/one_message.rs (definition first: users refused; users first, definition last: both pass; 120 s late: still refused), kit-broker batch_refusal tests.

Related: KIT-T2529 and KIT-T2545 are about builds waiting for a writer's edits (several files as one change); they do not cover this, the narrower "declared batch" there waits for Chris and nothing of it was built.

Limits: the message id depends on the transcript holding the call when the hook runs (in agent records of 2026-12-29 the calls of a message are written before their results; not measured inside a hook). Where it cannot be read, behaviour is as before. Edits that landed BEFORE the refused one stay landed. Other refusals (a file another writer claims) do not hold back the rest of a message.

## History
- [2026-12-29 11:56] (created) bug — Process failure (marblequest, rg-implementer a851f16a, 2026-12-29 11:50Z): a rename sent as several edits in one message, old constant…
