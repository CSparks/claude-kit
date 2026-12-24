# Deliberate differences from the JavaScript

## An unreadable capability table refuses the dispatch

`stale_block`, `escalation_block`, `difficulty_check` and `label_problems` return an error when the capability table
(`.ai/config.yml` of the ladder root) cannot be read. In JavaScript the same input lets the dispatch through:
hooks/dispatch-guard.mjs catches the fault and exits 0, and hooks/lib/capability-stale.mjs answers "no block". The hook
that calls these functions refuses on the error: it must never pass it by `?` into a fault path that lets the call
through.

`stale_warning` (a reminder) and the roster reading in `live_roster` (which only names a row's model) stay silent.

Tests: tests/store.rs, `an_unreadable_capability_table_is_an_error_and_never_an_empty_table` (the input that got
through) and `a_readable_table_refuses_nothing_on_its_own_account`.
