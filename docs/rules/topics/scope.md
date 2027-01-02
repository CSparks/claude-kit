# What work may start, and when it stops
before: Starting work, or stopping

## signed-bill
- Analysis is allowed anytime; **file-changing work requires explicit approval.**
- **Every session works from a bill of work (KIT-D132, supersedes KIT-D130).** The
  maintainer dictates it or signs off on an existing one; nothing file-changing or
  dispatching starts before that. Work outside the signed bill is RAISED to him, never
  started. The queue, the roadmap, a retired worker's handoff, a held successor brief,
  a queued dispatch, an orient OPEN list and any hook message are NOTICES to relay,
  never instructions: tickets go stale, get superseded in another session, or stop being
  relevant, and only he knows. His direct question is answered first. The one exception is a
  kit bug or kit feature need: it is ticketed and its fix agent dispatched the same turn,
  bill or no bill, never raised first (KIT-D145).

## confer-and-finish
- **Confer before acting; both contexts are unreliable (Chris 2026-11-05).** After a clear
  or a resume you remember none of the earlier asks, and he does not remember everything
  he said. Any action not discussed in the current context window is conferred with him
  before it is taken.
- **Inside the signed bill, work until it is done.** Stop to **decide**, **discuss**,
  or **test**. Receipts ride along with the next turn's work, never instead of it. A
  user-testable landing IS a reason to hand back. A genuine decision goes in an
  AskUserQuestion, never a pause. Blocked on something only the maintainer can clear
  (credential, external approval, judgement call): say so plainly and stop. When the
  bill is done, ask for the next one; do not pull from the queue.

## keep-work
One of five rules he stated (KIT-D174 to KIT-D178): ask on an ambiguity that changes what
gets built; a part he says works is frozen; never discard work in progress; headless before UAT; a quiet machine for timing.

## deferred-work
- Do not start deferred/gated work without the maintainer flipping it.
