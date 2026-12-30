---
id: KIT-T2620
title: checkout-holder refused an Edit of rapid-game/rust/core/rg-ui/src/paint/solid_tests.rs (a cfg(test) file of rg-ui) for 239 s saying a…
type: bug
status: review
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-30T09:58:48Z
updated: 2026-12-30T10:30:36Z
---

## Description
checkout-holder refused an Edit of rapid-game/rust/core/rg-ui/src/paint/solid_tests.rs (a cfg(test) file of rg-ui) for 239 s saying a build compiles it; the build was marblequest cargo test --no-run, which never compiles rg-ui's own tests. It also told the writer the crate was left half edited when it was not.

kit-bug-shape: cap:bug:checkout-holder-refused-an-edit-of-rapid-game-ru:206df40b
first seen in marblequest. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## Notes
2026-12-30, commit 395e177b. A build that has a crate only as a dependency lets an edit of that crate's own tests land at once, with one log line saying why. Test-only is proved, never guessed: a file under tests/, or a module reached only through a plain #[cfg(test)] line (with or without #[path]). Still held: any build of the crate itself or a shared round with one, any other form of the condition, a file that include!/include_str! names, a crate with a build.rs or a path of its own in its manifest, a file no line names. The 'half edited' line now says MAY BE for a crate whose edits no check has covered; IS stays for one that failed its last check. Tests: hook-holder-beat tests_of_dependency 4, wait 16, running_build 10, refusal_budget 1, unreached_budget 1; hook-shell-writes hold 17; kit-broker slots::tests_files, slots::tests_pure, rust_modules 13; hook-file-rules broken_crates 15. Not changed: the JavaScript twin hooks/lib/build-write-hold.mjs, which builds --wait uses, still reports such a file as held. In force from the next publish.

Not proved: a third crate that loads a dependency's test file through a #[path] into that crate's folder would have its file released too. hook-holder-beat/tests/wait.rs was red on main before this work (two hooks newly wired to edits were missing in its list); corrected with it.

## History
- [2026-12-30 09:58] (created) bug — checkout-holder refused an Edit of rapid-game/rust/core/rg-ui/src/paint/solid_tests.rs (a cfg(test) file of rg-ui) for 239 s saying a…
- [2026-12-30 10:30] (status) todo → review
