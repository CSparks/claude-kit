# Using the kit, and changing it
before: Changing the kit, or adding a rule

## search-q
Every search goes through the bare `q` command (shims in the plugin `bin/` on PATH). Fallback:
`node "<kit>/scripts/q.mjs"`, always quoted, never kept in an unquoted variable (a home dir
with a space word-splits it). `q code <text>` (code in every
language, docs, configs, tickets, across the repo and its framework submodule; filters
`--lang --path --kind --regex -i -w -C`), `q sym <name> [--type fn,struct,impl,use,mod]`,
`q file <glob>`, `q fts <terms>` (work items), `q show <id>`. Ranked, compact, exact — and
tracked (`search-report.mjs`): the share of greps against q is a measured regression.
- The query-gate redirects a grep to its exact `q` equivalent; follow it, don't route around it.
- Read a work-store item with `q show <id>` or the Read tool on ONE file; never sed/cat/grep/head on `.ai/`.
- Dependency sources (cargo registry, vendored crates): `q code <text> --registry <crate-version>`
  (e.g. `rapier3d-0.25.1`; a bare crate name works when Cargo.lock pins one version) — also `q sym`,
  same filters, absolute paths. Never grep `~/.cargo/registry` or a `vendor/` dir.
- A subagent brief says so: "Search with q, never grep." Agent definitions inherit it.
- q cannot do it? That is a kit feature: `cap feature "q: …" --project claude-kit`, a ticket
  the kit team builds. Never a silent grep.

## code-graph
Files stay small (pre-write gate warns at 300 lines, blocks at 600); the unit of work
is ONE small file. Locate it and read only it: `code-graph --query defines <symbol>` /
`importers-of <path>` / `surface <path>` — read the surface before opening the file.
The query-gate blocks tree-wide source greps. Read less to do more.

## no-windows
- **Routine usage of the kit opens no window (KIT-D251).** His words: "Routine usage of teh kit processes
  should not open windows." It holds for the kit's own processes, its tests too, and for what an agent's
  use of the kit starts: no console, no flash, no Alt-Tab entry. It does not cover other apps (a game, a
  program a project builds or runs), nor something an agent opens for him in a browser or because he asked.

## rules-in-kit
- **Every process rule he dictates goes into the kit the same turn** (the rule register),
  whether or not he names it a process rule.

His words are recorded that turn whatever the rule is (`t decide --file`). The rule itself goes in with
`t rule "<what to do, one line>" --id <name> --topic <topic> --source <decision id>` in the kit's checkout, or with
`cap feature "rule: <rule>" --project claude-kit` and the kit agent from any other project.

## rule-tiers
Three tiers. Tier 1 stands at every start and holds 6,000 characters; tier 2 is shown once a session when the work it is
about begins (`--act`); tier 3 is looked up here. A rule takes tier 3, or tier 2 when it names an act. Tier 1 is for a rule
that applies to nearly every turn in any project: `--tier 1` is refused when it would not fit, until another moves down. A
rule that repeats one is refused with the one it repeats: change that row, or say `--not-dup <id>`.

The contract, the rules message of a session and the rules of each agent file are made from the register
(`docs/rules/register.tsv`) by `t rule --sync`. A full text here is edited by hand.

His words: "Rules need to be tiered. There's no fucking way those are top-line rules and any rules like that should come
through and be managed by Claude Kit to PREVENT this kind of bloat." And: "Tiered and contextualized."
