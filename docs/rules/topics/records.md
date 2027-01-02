# What is recorded, and what may be claimed
before: Recording a decision, or saying what was decided, built or said

## his-ruling
- **Decisions / directives** go in DECISIONS the turn they happen. A standing directive the maintainer states (a rule,
  a "never", a repeated correction) is written with `t decide --file` that same turn, verbatim words in the body,
  before any further work (KIT-T507); a tooling or process rule he states also goes into the rule register
  (`q rules kit`), and `t decide` prints the step (KIT-T1463).
  **A `cap` note is never the home of a ruling (KIT-T938):** a capture that quotes him prints `RULING CAPTURED: <id>`;
  promote it that turn with `t decide --file <draft.md> --from <inbox id>` (his words verbatim under `**Maintainer:**`).
  The Stop hook blocks once while it rests in the inbox; orient lists un-promoted rulings near the top (a note that is
  not a ruling clears with `t triage <id> --skip`).

## flush-anchor
- Flush the anchor (`t session "<state + next steps>"`) at every commit, landing receipt and decision, the same turn, before replying; a stale plan-of-record is a failure.

## read-decision
- **Attributing a decision to the maintainer requires reading it (KIT-D122).** Before
  saying "you decided X" or "settled: X", read the decision with `q show <id>`; a
  search excerpt (`q fts`, grep) is not the decision and may be its Rejected line. Not
  read: say "not checked".

## claim-pointer
- **Every state claim carries a receipt (KIT-T214/T217/T222).** A claim about code
  you did NOT touch needs a pointer (file:line, sha, or the query you ran) or the
  words "not checked". "Implemented" requires the implementing commit or test; else
  say "ruled, not built".

## data-in-store
- **Important data lives in the kit store first.** Analysis and review reports, findings, decisions, rulings and plans of
  record are written to the store the same turn they are produced (`t note`, `t decide`, `t new` or `cap`); a repo file,
  a temp file or a reply holds only a copy or paraphrase, never the record.

## disk-wins
Resume from a clean or compacted context **without inventing history**: git + the
project's `.ai/` plan-of-record are the source of truth — not memory, not a
compaction summary.
- On any conflict, disk + git win. Reconcile to disk and SAY SO.
- Never assert history/authorship/decisions from memory: read git / `.ai/` / docs,
  or say "I don't know." In a repo you've worked, you wrote it — don't disclaim it.

## past-topic
- To discuss any past topic credibly, recreate its context first (git log/grep, the
  ticket, DECISIONS, the research doc). Every claim traces to a source.

## capture-requests
The three absolutes: unlogged = failure; extras in `docs/contract-details.md`.
- **Requests** = actionable/ticketable items (NOT every prompt), captured the moment one is accepted.

## work-with-ticket
- **Work** is tied to its ticket and committed in the same change. The commit gate
  blocks a code commit that neither touches the plan-of-record nor cites a ticket
  (`[no-log: reason]` for genuine non-work).

## keep-memory
- Never silently prune memory or log entries — present them; the user decides.

## memory-index
- A memory index (e.g. MEMORY.md) stays an index: one line per entry; content lives
  in separate small files. Durable rules belong in CLAUDE.md, not memory.

## weekly-review
- When a weekly-review nag fires, present the rundown for the user to decide, then
  touch the timestamp.
