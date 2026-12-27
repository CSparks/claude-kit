---
id: KIT-T2433
title: t decide and t session cannot write the session anchor in rapid-game: claude-kit-store-roots\rapid-game\.ai is reported as a link that…
type: bug
status: done
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-27T12:57:21Z
updated: 2026-12-27T13:22:42Z
fixed_commit: 98356f36
---

## Description
t decide and t session cannot write the session anchor in rapid-game: claude-kit-store-roots\rapid-game\.ai is reported as a link that does not lead to this project's configured store

kit-bug-shape: cap:bug:t-decide-and-t-session-cannot-write-the-session-:d16414d7
first seen in rapid-game. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] t session writes rapid-game's anchor through its machine-local store root; a root linked elsewhere is still refused

## Plan
1.

## Notes
Cause: the anchor guard (JS and Rust) allowed a linked .ai only when the root was a registered checkout path; a central store is reached through claude-kit-store-roots/<name>, never one, so every anchor write there was refused. The Rust agent roster carried its own exception; the guard did not. Fix: the guard allows that root its own project's store and the roster exception is removed. Tests: scripts/anchor-guard.test.mjs and kit-store only_the_configured_store_mount_is_written_through.

## History
- [2026-12-27 12:57] (created) bug — t decide and t session cannot write the session anchor in rapid-game: claude-kit-store-roots\rapid-game\.ai is reported as a link that…
- [2026-12-27 13:22] (comment) criterion added: t session writes rapid-game's anchor through its machine-local store root; a root linked elsewhere is still refused
- [2026-12-27 13:22] (comment) ticked: t session writes rapid-game's anchor through its machine-local store root; a root linked elsewhere is still refused
- [2026-12-27 13:22] (status) todo → done
