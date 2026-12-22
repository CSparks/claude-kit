# Models capability: weekly reassessment (2026-12-21)

Extends `models-capability-2026-12-14.md`; the last web-researched note was `models-capability-2026-12-02.md`. Grades: A = Anthropic, B = named hands-on, C = aggregator, M = maintainer's quoted decision. Opus 5.6 and Sonnet 5.6 shipped on 2026-12-21, so the 2026-12-14 basis (no new models) no longer holds.

KIT-D193 (2026-12-13, "Model table doesn't change right now.") held the table and aliases. This run is on his later answer "Run the refresh" (2026-12-21); it moves the opus and sonnet aliases, which goes against that decision. No row family changes.

## Lineup (A, fetched 2026-12-21)
- fable `claude-fable-5-2` $8/$40 per MTok, default effort high.
- opus `claude-opus-5-6` $4/$20, default effort medium. New; alias was `claude-opus-5-5`.
- sonnet `claude-sonnet-5-6` $2/$10, default effort medium (5.5 was high). New; alias was `claude-sonnet-5-5`.
- haiku `claude-haiku-5-5` from $0.10/$0.50, default effort medium.
- Overview: "start with Claude Opus 5.6 for most workloads"; Fable 5.2 where Opus at higher effort falls short.
- choosing-a-model matrix: Fable = highest capability, hours-long sessions; Opus = complex agentic coding, large-scale refactoring, systems engineering, vision; Sonnet = bug fixes, targeted code, agentic tool use; Haiku = high volume and subagent tasks.

## Evidence this run
- **Announcement (A, 2026-12-21).** Opus 5.6 / Sonnet 5.6 / Fable 5.2 / Opus 5.5: FrontierCode 2.0 57.6 / 52.1 / 50.2 / 47.3%; Terminal-Bench 4.1 73.0 / 67.9 / 68.0 / 69.2%; Terminal-Bench-Science 79.3 / 74.9 / 74.6 / 58.7%; BenchCAD 2.1 91.4 / 82.0 / 83.5 / 65.3; RoboDojo 82.2 / 59.6 / 64.9 / 39.4%; AA index 65 / 59 / 62 / 55. Sonnet 5.6 Terminal-Bench is below Sonnet 5.5 (68.8%). At medium effort: FrontierCode 56% Opus 5.6, 47% Sonnet 5.6 at $0.59 a rollout. In Claude Code, Sonnet 5.6 costs about 10% more than 5.5 at default levels.
- **CodeRabbit (B, Flores and Vijay, 2026-12-21), code review only.** Known issues caught at Low / High: Opus 5.6 73.0 / 75.5%, Sonnet 5.6 70.3 / 70.3%, Opus 5.5 39.2 / 62.8%, Sonnet 5.5 34.7 / 55.1%. Precision fell (38% against 55% for 5.5 at High). Advice: Sonnet 5.6 at Low or Medium for everyday code generation, with scope limits because it sometimes makes unrequested changes; Opus 5.6 for planning, investigation and long build-heavy tasks.
- **Claire Vo, Lenny's Newsletter (B, 2026-12-21).** Sonnet 5.6 took over much everyday Opus work at half the price; Opus 5.6 ran 12 hours autonomously but rewrote 27 courses before checking in; both "great code, terrible taste".
- **Digital Applied (B, team byline, 2026-12-21), 3D CAD parts at high effort.** Sonnet 5.6, Opus 5.6 and Opus 5.5 passed 36 of 36; Sonnet was cheapest on all four parts ($0.45 against $0.98 on the gearbox). Engineering parts with measured dimensions, not game assets.
- **Haiku 5.5 (unchanged model).** OpenRouter (B, 2026-10-30): 25 of 25 hidden tests and 3 of 3 bug fixes at 19 to 30 times below Opus cost. Bito (B, Amar Goel, updated 2026-11-30): overall 67.4% against Opus 5.5 85.0% and Fable 5.2 83.1%. No newer hands-on report found.
- **Dispatch ledger (claude-kit store, read 2026-12-21).** Completed: build sonnet 16 at about 150k tokens, fix sonnet 13 at about 98k, fix haiku 11 at about 165k, research sonnet 21 at about 103k. It shows use and tokens, not quality; it records family, not version (5.6 runs not checked).

## Per-job table, ranked by cost per landing (cheapest first)
| Rank | Job | Table family | Verdict | Basis |
|---|---|---|---|---|
| 1 | chore | haiku | Confirmed. | A (choosing-a-model 2026-12-21: Haiku for subagent and high-volume tasks), B (OpenRouter 2026-10-30) |
| 1 | run-monitor | haiku | Confirmed. | A (choosing-a-model 2026-12-21), M (KIT-D171, Chris 2026-11-18) |
| 2 | targeted-change | haiku (alt local-qwen, fallback sonnet) | Confirmed. Local lane unprobed. | A (models overview 2026-12-21), B (OpenRouter 2026-10-30), M (Chris 2026-10-10) |
| 3 | wiring | sonnet | Confirmed. | A (choosing-a-model 2026-12-21: agentic tool use), B (Claire Vo 2026-12-21) |
| 4 | fix | sonnet | Confirmed. Half the price of Opus; review catch at Low within 3 points of Opus. | A (choosing-a-model 2026-12-21: bug fixes), B (CodeRabbit 2026-12-21) |
| 5 | refactor | sonnet | Confirmed with the standing caveat: file list and build gate in the brief, scope stated. | A (choosing-a-model 2026-12-21 names Opus for large-scale refactoring), B (CodeRabbit 2026-12-21), M (Chris 2026-10-12) |
| 6 | research | sonnet | Confirmed at low effort. | A (announcement 2026-12-21: Terminal-Bench-Science 74.9 against Opus 79.3), B (CodeRabbit 2026-12-21) |
| 7 | build | sonnet (fallback opus) | Confirmed for exhaustive briefs. | B (CodeRabbit 2026-12-21: Sonnet for code generation, Opus for long build-heavy tasks), A (announcement 2026-12-21) |
| 8 | design | opus | Confirmed. | A (models overview 2026-12-21), B (CodeRabbit 2026-12-21: Opus for planning) |
| 9 | ui-creative | opus | Confirmed. Taste gap reported for both models. | A (choosing-a-model 2026-12-21: vision-heavy work), B (Claire Vo 2026-12-21) |
| 10 | asset | opus | Stays. Opus leads Sonnet on geometry; Sonnet also passed a small CAD test. | A (announcement 2026-12-21: BenchCAD 91.4 against 82.0), B (Digital Applied 2026-12-21), M (Chris 2026-10-06) |
| 11 | forensic | opus | Confirmed. | B (CodeRabbit 2026-12-21: Opus for investigation, 85.1% critical bugs at High against 77.3%), A (announcement 2026-12-21) |
| 12 | coordination | sonnet | Stays. | M (Chris 2026-10-17, KIT-D098), A (choosing-a-model 2026-12-21) |
| 13 | plan | opus (fallback fable) | Confirmed. Fallback: see exceptions. | A (announcement and overview 2026-12-21), B (CodeRabbit 2026-12-21) |
| 14 | greenfield | opus | Confirmed. | A (choosing-a-model 2026-12-21: complex systems engineering), B (Claire Vo 2026-12-21), M (Chris 2026-10-28) |
| 15 | deep | fable (explicit only) | Stays. Anthropic still names Fable the highest capability. | A (choosing-a-model 2026-12-21), M (KIT-D061, KIT-D076) |

## Sources
- A: https://platform.claude.com/docs/en/models/overview
- A: https://platform.claude.com/docs/en/about-claude/models/choosing-a-model
- A: https://www.anthropic.com/claude-opus-5-6-and-sonnet-5-6
- B: https://www.coderabbit.ai/blog/claude-opus-sonnet-5-6-code-review
- B: https://www.lennysnewsletter.com/p/opus-56-sonnet-great-code-bad-ideas
- B: https://www.digitalapplied.com/blog/claude-opus-5-6-3d-modeling-agentic-work
- B: https://openrouter.ai/blog/insights/claude-opus-vs-sonnet-vs-haiku/ (carried from 2026-12-02, not re-fetched)
- B: https://bito.ai/blog/claude-fable-5-2-vs-opus-5-5-sonnet-haiku/
- M: KIT-D061, KIT-D076, KIT-D098, KIT-D171 and the quotes in `.ai/config.yml` row sources

## Exceptions
- No family change is applied. Two are raised for review below (plan fallback and deep; targeted-change).
- For Chris: Opus 5.6 outscores Fable 5.2 on the announcement's figures above at half the price, so Fable as the plan fallback and the deep family is now doubtful; vendor figures only, no hands-on comparison found.
- For Chris: the rows' effort values were set for the 5.5 models; CodeRabbit finds Low or Medium enough on both 5.6 models, for code review only.
- Refresh script flag: targeted-change is a haiku row, yet 36 of 36 assessed dispatches were assessed sonnet. Proposed: review that row's family; not applied.
- The plan row's cost text says Fable costs 2.5x Opus; today's prices make it 2x.
