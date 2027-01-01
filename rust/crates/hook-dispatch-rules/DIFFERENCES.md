# Deliberate differences from the JavaScript

## New world generation steps name their machines (KIT-T2686)

`dispatch_worldgen` is part of the `framework-checked` check: a plan or build brief that adds steps to world generation
names the `rg-machines` machines it adds and what each reads, or why the work is no machine. The JavaScript passes a
brief that names a crate. Tests: tests/worldgen_machines.rs.

## The agent gate names the tag of a joint landing (KIT-T2702)

Its last row, and the digest, tell a brief that orders a commit of several writers' files to name `[commit-foreign:]` for
the commit message. The JavaScript's text leaves it to commit-gate's refusal. Tests: tests/joint_landing.rs.

## Items come from the database (KIT-D221)

`store_docs` and `ticket_types` ask the work-item database which decisions and tickets there are; the JavaScript lists
the folders. An item written and not yet read into the database is not seen. When the database cannot answer, the check
passes and the hook says so. `store_docs` still opens each item the database names, for its text: the reader gives none.

## An unreadable capability table refuses the dispatch

`stale_block`, `escalation_block`, `difficulty_check` and `label_problems` return an error when the capability table
(`.ai/config.yml` of the ladder root) cannot be read. In JavaScript the same input lets the dispatch through:
hooks/dispatch-guard.mjs catches the fault and exits 0, and hooks/lib/capability-stale.mjs answers "no block". The hook
that calls these functions refuses on the error: it must never pass it by `?` into a fault path that lets the call
through.

`stale_warning` (a reminder) and the roster reading in `live_roster` (which only names a row's model) stay silent.

Tests: tests/store.rs, `an_unreadable_capability_table_is_an_error_and_never_an_empty_table` (the input that got
through) and `a_readable_table_refuses_nothing_on_its_own_account`.
