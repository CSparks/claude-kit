---
id: KIT-T1627
title: code-graph importers-of returns a silent [] for every Rust file: resolveImport (scripts/code-graph.mjs:200) resolves only specifiers startin
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-11-28T19:06:20Z
updated: 2026-11-28T19:06:20Z
---

## Description
code-graph importers-of returns a silent [] for every Rust file: resolveImport (scripts/code-graph.mjs:200) resolves only specifiers starting with '.', so use crate::/super::/self::, mod x; and other-crate paths never become edges, and notIndexedDiagnostic stays quiet because the path is indexed (measured 2026-11-28 in rapid-game: importers-of rust/world/rg-townplan/src/ring.rs and src/lots.rs both [] though blocks.rs, trailer/lay.rs and rounding.rs import them; found under KIT-T1625)

kit-bug-shape: cap:bug:code-graph-importers-of-returns-a-silent-for-eve:acc190b2
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [ ]

## Plan
1.

## History
- [2026-11-28 19:06] (created) bug — code-graph importers-of returns a silent [] for every Rust file: resolveImport (scripts/code-graph.mjs:200) resolves only specifiers startin
