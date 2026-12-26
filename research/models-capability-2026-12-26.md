# Models capability: weekly reassessment (2026-12-26)

Extends `models-capability-2026-12-21.md`. Grades: A = Anthropic, B = named hands-on, C = aggregator, M = maintainer's quoted decision.

This run applies KIT-D230. Chris 2026-12-26: "Opus 5.6 is probably the best. Forget about Fable and SOnit5.6 displaces 5.5" ("SOnit5.6" read as Sonnet 5.6).

## Lineup (A, fetched 2026-12-26)
- Same four current models and prices as 2026-12-21: `claude-fable-5-2` $8/$40, `claude-opus-5-6` $4/$20, `claude-sonnet-5-6` $2/$10, `claude-haiku-5-5` from $0.10/$0.50 per MTok. Default effort: fable high, the other three medium.
- Overview: start with Opus 5.6 for most workloads.
- choosing-a-model matrix: Opus 5.6 = complex agentic coding, large-scale refactoring, complex systems engineering, vision; Sonnet 5.6 = bug fixes, targeted code generation, agentic tool use; Haiku 5.5 = high-volume processing and subagent tasks.
- Anthropic still names Fable 5.2 the highest available capability. The table follows Chris's ruling against that line.

## Evidence this run
- Fetched again: the two Anthropic pages above.
- Not fetched again: the hands-on reports (CodeRabbit, Claire Vo, Digital Applied, OpenRouter) and the announcement figures.
- The announcement figures (carried) have Opus 5.6 above Fable 5.2 on FrontierCode, Terminal-Bench and BenchCAD. Vendor figures only; no hands-on comparison was found.
- No new source compares the models on planning or deep work. The `plan` and `deep` rows rest on the ruling.

## Per-job table, ranked by cost per landing (cheapest first)
| Rank | Job | Table family | Verdict | Basis |
|---|---|---|---|---|
| 1 | chore | haiku | Confirmed. | A (choosing-a-model 2026-12-26: subagent and high-volume tasks) |
| 1 | run-monitor | haiku | Confirmed. | A (choosing-a-model 2026-12-26), M (Chris 2026-11-18, KIT-D171) |
| 2 | targeted-change | haiku (alt local-qwen, fallback sonnet) | Stays on the ruling; see Exceptions. Local lane unprobed. | A (models overview 2026-12-26), M (Chris 2026-10-10) |
| 3 | wiring | sonnet | Confirmed on 5.6. | A (choosing-a-model 2026-12-26: agentic tool use), M (Chris 2026-12-26, KIT-D230) |
| 4 | fix | sonnet | Confirmed on 5.6. | A (choosing-a-model 2026-12-26: bug fixes), M (Chris 2026-12-26, KIT-D230) |
| 5 | refactor | sonnet | Confirmed with the standing caveat: file list and build gate in the brief. | A (choosing-a-model 2026-12-26 names Opus for large-scale refactoring), M (Chris 2026-10-12; Chris 2026-12-26, KIT-D230) |
| 6 | research | sonnet | Confirmed at low effort. | A (choosing-a-model 2026-12-26: data analysis, agentic tool use), M (Chris 2026-12-26, KIT-D230) |
| 7 | build | sonnet (fallback opus) | Confirmed for exhaustive briefs. | A (choosing-a-model 2026-12-26: targeted code generation), M (Chris 2026-12-26, KIT-D230) |
| 8 | coordination | sonnet | Stays. | M (Chris 2026-10-17, KIT-D098; Chris 2026-12-26, KIT-D230) |
| 9 | design | opus | Confirmed. | A (models overview 2026-12-26), M (Chris 2026-12-26, KIT-D230) |
| 10 | ui-creative | opus | Confirmed. | A (choosing-a-model 2026-12-26: vision-heavy work), M (Chris 2026-12-26, KIT-D230) |
| 11 | asset | opus | Stays. | A (models overview 2026-12-26), M (Chris 2026-10-06; Chris 2026-12-26, KIT-D230) |
| 12 | forensic | opus | Confirmed. | A (choosing-a-model 2026-12-26: complex agentic work), M (Chris 2026-12-26, KIT-D230) |
| 13 | greenfield | opus | Confirmed. | A (choosing-a-model 2026-12-26: complex systems engineering), M (Chris 2026-10-28; Chris 2026-12-26, KIT-D230) |
| 14 | plan | opus (no fallback) | Changed: the fable fallback is removed. | M (Chris 2026-12-26: "Opus 5.6 is probably the best. Forget about Fable and SOnit5.6 displaces 5.5", KIT-D230) |
| 15 | deep | opus (explicit only) | Changed: fable to opus. | M (Chris 2026-12-26: "Opus 5.6 is probably the best. Forget about Fable and SOnit5.6 displaces 5.5", KIT-D230) |

## Exceptions
- targeted-change: the refresh script flags it for review (table haiku, assessed sonnet on 38 of 38 dispatches; its ledger shows no haiku landing). No family change is applied; the row rests on Chris's 2026-10-10 ruling.

## Aliases
`opus` and `sonnet` moved to 5.6 on 2026-12-21 (KIT-D208). No newer model since. The `fable` alias stays as a label for the family; no row names it.

## Sources
- A: https://platform.claude.com/docs/en/models/overview
- A: https://platform.claude.com/docs/en/about-claude/models/choosing-a-model
- M: KIT-D098, KIT-D171, KIT-D230 and the quotes in `.ai/config.yml` row sources
- Carried hands-on sources: listed in `models-capability-2026-12-21.md`

## Outside this table
The difficulty rubric (`hooks/lib/difficulty.mjs`) still maps its `extreme` tier to fable, so a dispatch assessed `extreme` still resolves to fable until that code changes.
