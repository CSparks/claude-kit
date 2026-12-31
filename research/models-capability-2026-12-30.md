# Models capability: weekly reassessment (2026-12-30)

Extends `models-capability-2026-12-26.md`. Grades: A = Anthropic, B = named hands-on, C = aggregator, M = maintainer's quoted decision.

This run applies KIT-D252: a check only. No job, alias or price rule changes (KIT-D193 stands). The ruling KIT-D230 stands: no Fable, Opus 5.6 is top, Sonnet 5.6 replaces 5.5.

## Lineup (A, fetched 2026-12-30)
- Same four current models and prices as 2026-12-26: `claude-fable-5-2` $8/$40, `claude-opus-5-6` $4/$20, `claude-sonnet-5-6` $2/$10, `claude-haiku-5-5` from $0.10/$0.50 per MTok. Default effort: fable high, the other three medium.
- Haiku 5.5 costs $0.50/$2.50 per MTok on a prompt over 100,000 tokens (pricing page).
- Overview: start with Opus 5.6 for most workloads. It still names Fable 5.2 for demanding reasoning and long-horizon agentic work, and choosing-a-model names it the highest available capability. The table follows Chris's ruling against that line.
- choosing-a-model matrix, unchanged: Opus 5.6 = complex agentic coding, large-scale refactoring, complex systems engineering, vision, computer use; Sonnet 5.6 = bug fixes, targeted code generation, data analysis, agentic tool use; Haiku 5.5 = high-volume processing, cost-sensitive work, subagent tasks.
- Release notes: the newest entry is 2026-12-22 (no model in it). No model was released after 2026-12-21.
- Deprecations: `claude-opus-4-5` retires 2027-01-22. No alias or row uses it. No current model is deprecated.

## Evidence this run
- Fetched 2026-12-30 (A): models overview, choosing-a-model, pricing, release notes (first part, newest first), model deprecations.
- Fetched 2026-12-30 (A): the optimizing-for-cost page. The part read measures Opus 5.5 and Sonnet 5.5, not the 5.6 models. There, Opus 5.5 at low effort cost about 7% more per solved SWE-bench Pro task than Sonnet 5.5 at its default, at about the same solve rate.
- New to these notes (B), dated 2026-12-22, one author, two small jobs run twice each: ContextBolt, Claude Code 2.1.355 at medium effort. All of Opus 5.6, Sonnet 5.6, Haiku 5.5 and Fable 5.2 fixed every planted bug. Bug-fix cost per run: Haiku $0.005 to $0.006, Sonnet $0.10, Opus $0.19 to $0.25. The jobs are too small to move a row.
- Not confirmed (seen only in search summaries, pages not opened): Artificial Analysis and GDPval figures for Opus 5.6 against Sonnet 5.6, temporary plan limit increases through 2027-01-03, and new safeguards on Opus 5.6 for AI research prompts.
- No new source compares the 5.6 models on planning or deep work. The `plan` and `deep` rows rest on the ruling.

## Per-job table, ranked by cost per landing (cheapest first)
| Rank | Job | Table family | Verdict | Basis |
|---|---|---|---|---|
| 1 | chore | haiku | Holds. | A (choosing-a-model 2026-12-30: subagent and high-volume tasks) |
| 1 | run-monitor | haiku | Holds. | A (choosing-a-model 2026-12-30), M (Chris 2026-11-18, KIT-D171) |
| 2 | targeted-change | haiku (alt local-qwen, fallback sonnet) | Holds; see Exceptions. Local lane unprobed. | A (models overview 2026-12-30), B (ContextBolt 2026-12-22), M (Chris 2026-10-10) |
| 3 | wiring | sonnet | Holds. | A (choosing-a-model 2026-12-30: agentic tool use), M (Chris 2026-12-26, KIT-D230) |
| 4 | fix | sonnet | Holds. | A (choosing-a-model 2026-12-30: bug fixes), M (Chris 2026-12-26, KIT-D230) |
| 5 | refactor | sonnet | Holds with the standing caveat: file list and build gate in the brief. | A (choosing-a-model 2026-12-30 names Opus for large-scale refactoring), M (Chris 2026-10-12; Chris 2026-12-26, KIT-D230) |
| 6 | research | sonnet | Holds at low effort. | A (choosing-a-model 2026-12-30: data analysis, agentic tool use), M (Chris 2026-12-26, KIT-D230) |
| 7 | build | sonnet (fallback opus) | Holds for exhaustive briefs; see Exceptions. | A (choosing-a-model 2026-12-30: targeted code generation), M (Chris 2026-12-26, KIT-D230) |
| 8 | coordination | sonnet | Holds. | M (Chris 2026-10-17, KIT-D098; Chris 2026-12-26, KIT-D230) |
| 9 | design | opus | Holds. | A (models overview 2026-12-30), M (Chris 2026-12-26, KIT-D230) |
| 10 | ui-creative | opus | Holds. | A (choosing-a-model 2026-12-30: vision-heavy work), M (Chris 2026-12-26, KIT-D230) |
| 11 | asset | opus | Holds. | A (models overview 2026-12-30), M (Chris 2026-10-06; Chris 2026-12-26, KIT-D230) |
| 12 | forensic | opus | Holds. | A (choosing-a-model 2026-12-30: complex agentic work), M (Chris 2026-12-26, KIT-D230) |
| 13 | greenfield | opus | Holds. | A (choosing-a-model 2026-12-30: complex systems engineering), M (Chris 2026-10-28; Chris 2026-12-26, KIT-D230) |
| 14 | plan | opus (no fallback) | Holds on the ruling. | M (Chris 2026-12-26: "Opus 5.6 is probably the best. Forget about Fable and SOnit5.6 displaces 5.5", KIT-D230) |
| 15 | deep | opus (explicit only) | Holds on the ruling. | M (Chris 2026-12-26: "Opus 5.6 is probably the best. Forget about Fable and SOnit5.6 displaces 5.5", KIT-D230) |

## For Chris
- No change to ask for. Nothing found since 2026-12-26 gives a reason to move a job to another model, move an alias or alter a price rule.

## Exceptions (ledger flags that are not proposals)
- targeted-change: table haiku, assessed sonnet on 38 of 38 dispatches, no haiku landing in the ledger. The difficulty assessment picks the model of each dispatch (KIT-D170), so these already run on sonnet. Relabelling the row would save nothing, and the evidence still has haiku able to do such a change. The row rests on Chris's 2026-10-10 ruling.
- build: the refresh flags 6 opus landings on the sonnet row. Opus is that row's fallback. The ledger counts alone give no reason to move the row.
- fix: the ledger also holds 11 haiku landings. It does not record how hard those were against the sonnet ones, so they are not evidence for moving the row.
- Ledger since 2026-12-26: new are the `build` flag, `fix` sonnet landings from 26 to 32, `plan` from 1 to 2 and `deep` from 0 to 1. The 11 haiku landings on `fix` are not new.

## Aliases
`opus` and `sonnet` moved to 5.6 on 2026-12-21 (KIT-D208). No newer model since. The `fable` alias stays as a label for the family; no row names it.

## Sources
- A: https://platform.claude.com/docs/en/models/overview
- A: https://platform.claude.com/docs/en/about-claude/models/choosing-a-model
- A: https://platform.claude.com/docs/en/about-claude/pricing
- A: https://platform.claude.com/docs/en/release-notes/overview
- A: https://platform.claude.com/docs/en/about-claude/model-deprecations
- A: https://platform.claude.com/docs/en/about-claude/models/optimizing-for-cost-and-intelligence
- B: https://contextbolt.com/blog/opus-vs-sonnet/
- M: KIT-D098, KIT-D171, KIT-D230, KIT-D252 and the quotes in `.ai/config.yml` row sources
- Older hands-on sources: listed in `models-capability-2026-12-21.md`

## Outside this table
- The difficulty rubric (`hooks/lib/difficulty.mjs`) now maps its `extreme` tier to opus, so the note of 2026-12-26 on that point is settled.
- The kit's recorded haiku price is the one for prompts up to 100,000 tokens. Longer haiku runs cost five times that rate; they stay far below sonnet.
