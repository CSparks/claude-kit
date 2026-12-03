# Models capability: weekly reassessment (2026-12-02)

Extends `models-capability-2026-11-25.md`. Grades: A = Anthropic, B = named hands-on, C = aggregator, M = maintainer's quoted decision. The ticket names 2026-12-03 (UTC); the refresh gate names the note by the local calendar date (KIT-T641), 2026-12-02, so the note and the re-dating carry that date. This run fetched the Anthropic pages directly (curl; no web-search tool), so B and C evidence is what those fetches reached, not a search sweep.

## Lineup (grade A, fetched 2026-12-02)
Models overview https://platform.claude.com/docs/en/models/overview lists the same four current models and prices as 2026-11-25; every alias in `dispatch.aliases` resolves to the newest model of its family.
- fable `claude-fable-5-2` $8/$40 per MTok, released 2026-11-09, default effort high.
- opus `claude-opus-5-5` $4/$20, default effort medium.
- sonnet `claude-sonnet-5-5` $2/$10, default effort high.
- haiku `claude-haiku-5-5` from $0.10/$0.50, default effort medium.
- Guidance, unchanged: "start with Claude Opus 5.5 for most workloads. Use Claude Fable 5.2 for demanding reasoning and long-horizon agentic work, or when your evals on Claude Opus 5.5 at higher effort still fall short."
- Mythos 5.2 is limited availability, not a dispatch target. Fable 5.1 and older are legacy. No model or alias is unresolved.

## Evidence this run
- **Fable 5.2 against Opus 5.5 (A, announcement 2026-11-09, the comparison earlier tables lacked):** Fable 5.2 is "a step above Opus 5.5 in almost all the capabilities we evaluated": FrontierCode 2.0 49.1% at Xhigh against Opus 5.5's best 45.5%; FrontierSWE v2 69.9% against 62.3%; BenchCAD 2.1 (hardware geometry) 83.5 against 65.3 at Max. At equal score, Fable 5.2 at High (45.3%) matches Opus 5.5 at Max (45.5%) for about half the cost per task; Fable High costs $6.72 a task against $2.48 at Medium (system card figure, quoted by CodeRabbit). Opus 5.5 at its default effort stays the cheaper landing; Fable pays only where Opus at high effort falls short. Anthropic names Opus 5.5 "our strongest daily driver" and Fable as advisor or orchestrator.
- **Fable 5.2 hands-on (B, CodeRabbit 2026-11-20):** best known-issue coverage in its code-review benchmark (63 to 66 of 81, 77.8% to 81.5%) at 40 to 64 nitpicks a run; on a separate 85-issue set 57.6% to 63.5%. Single-run game build at xhigh: Fable tested for over an hour (62% of active time), context about 800k tokens. Bito (via CodeRabbit): Fable at medium scored 81.0% on two hard coding tasks for $8.13 a session.
- **Sonnet 5.5 against Opus 5.5 (B, CodeRabbit 2026-09-28):** on 13 hard known-bug cases Sonnet 5.5 caught 6, Opus 5.5 Standard 8 and Max 10; Sonnet's Claude calls cost about $0.47 a review, about 40% of Sonnet 5's; in a side-by-side build Sonnet 5.5 finished in 29:27 against Opus 5.5's 44:50 with near identical results. Anthropic's launch table has Sonnet within about 3 points of Opus on most rows.
- **Three tiers on small tasks (B, OpenRouter 2026-10-30):** all three passed 25 of 25 hidden-test attempts and 3 of 3 Claude Code bug fixes; Haiku cost 19 to 30 times less than Opus per task, Sonnet half to two thirds of Opus; Artificial Analysis index 57.6 Opus, 56.0 Sonnet, 43.4 Haiku (C).
- **Dispatch-outcome ledger (claude-kit, road-generator, groovegrid stores; 2026-11-25 to 2026-12-02):** 781 dispatches, every one `completed`, so it shows use and token cost, not quality. Average tokens: fix on sonnet 280 runs at about 297k, on opus 77 runs at about 297k (same tokens at twice the price, so an opus fix costs about 2x a sonnet fix); build on sonnet 111 at about 431k, on opus 25 at about 431k; greenfield on opus 63 at about 552k (sonnet 7 at about 273k); wiring on sonnet 39 at about 122k; plan on opus 38 at about 380k, on fable 2; research on sonnet 34 at about 102k, on opus 2 at about 220k; refactor on opus 7 at about 326k, on sonnet 1; design on opus 6; forensic on opus 5; haiku fix 2. Fable ran 4 dispatches in the week, so the weekly limit is spent on sonnet and opus.
- **Plan note (A, announcement):** Fable is included for up to 50% of weekly usage limits on Pro and standard Team seats this launch week; a promotion, not a table input.

## Per-job table, ranked by cost per landing (cheapest first)
Cost per landing = per-token price x tokens a job burns x retry rate. List prices: Haiku 5.5 is 20x cheaper than Sonnet on input; Sonnet is half of Opus; Fable 5.2 is 2x Opus. The ledger shows sonnet and opus burning equal tokens on fix and build, so opus costs about 2x per landing on those rows.

| Rank | Job | Table family | Verdict | Basis |
|---|---|---|---|---|
| 1 | chore | haiku | Confirmed. Haiku passed every small task at 19 to 30 times below Opus cost. | A (models overview 2026-12-02, choosing-a-model: Haiku for subagent tasks), B (OpenRouter 2026-10-30) |
| 1 | run-monitor | haiku | Confirmed. Submitting a run and reading its filtered result is automation. | M (KIT-D171, Chris 2026-11-18), A (choosing-a-model 2026-12-02) |
| 2 | targeted-change | haiku (alt local-qwen, fallback sonnet) | Confirmed. OpenRouter: Haiku passed all hidden-test and bug-fix runs; the sonnet fallback above about 100k tokens stands. | B (OpenRouter 2026-10-30), A (models overview 2026-12-02), M (Chris 2026-10-10) |
| 3 | wiring | sonnet | Confirmed. 39 sonnet dispatches at about 122k tokens, all completed. | A (choosing-a-model: Sonnet for agentic tool use), ledger 2026-12-02 |
| 4 | fix | sonnet | Confirmed. 280 sonnet fixes at about 297k tokens against 77 opus at the same tokens: sonnet is half the cost per landing. | A (Sonnet 5.5 launch table within about 3 points of Opus), B (CodeRabbit 2026-09-28, OpenRouter 2026-10-30), ledger 2026-12-02 |
| 5 | refactor | sonnet | Confirmed with the standing caveat (file list and build gate in the brief; opus for a brief over about 10 files with no list). | A (choosing-a-model: Opus for large-scale refactoring), B (CodeRabbit 2026-09-28), M (Chris 2026-10-12) |
| 6 | research | sonnet | Confirmed at low effort. Sonnet research costs about 102k tokens against about 220k on opus. | A (choosing-a-model 2026-12-02), ledger 2026-12-02 |
| 7 | build | sonnet (fallback opus) | Confirmed for exhaustive briefs. 111 sonnet builds against 25 opus at equal tokens; CodeRabbit's side-by-side build was 1.5x faster on Sonnet with near identical output. | B (CodeRabbit 2026-09-28), A (Sonnet 5.5 launch table), ledger 2026-12-02 |
| 8 | design | opus | Confirmed. Overview still says start with Opus 5.5 for most workloads. | A (models overview 2026-12-02, announcement 2026-11-09) |
| 9 | ui-creative | opus | Confirmed, no change. Opus is the "strongest daily driver"; Sonnet stays a candidate for Chris to judge. | A (announcement 2026-11-09, models overview 2026-12-02) |
| 10 | asset | opus | Maintainer decision stands. New evidence does not move it: Fable 5.2 leads on geometry (BenchCAD 2.1 83.5 against Opus 65.3 at Max; Unity quote on 3D scenes) but at Fable cost, and no source tests Opus against Sonnet on spatial work. | M (Chris 2026-10-06 and 2026-10-29), A (announcement 2026-11-09) |
| 11 | forensic | opus | Confirmed. CodeRabbit hard cases Opus 8 to 10 of 13 against Sonnet 6 of 13; Fable stays the escalation at 2x Opus. | B (CodeRabbit 2026-09-28, 2026-11-20), A (announcement 2026-11-09) |
| 12 | coordination | sonnet | Maintainer decision stands. Anthropic names Fable as orchestrator, a 2x-Opus choice; no test contradicts Sonnet for dispatch and relay work. | M (Chris 2026-10-17, KIT-D098), A (choosing-a-model 2026-12-02) |
| 13 | plan | opus (fallback fable) | Confirmed. Fable 5.2 at High matches Opus 5.5 at Max for half the cost, but Opus at default effort is cheaper than both; fallback stays for plans Opus at high effort cannot close. | A (announcement 2026-11-09, models overview 2026-12-02), B (CodeRabbit 2026-11-20) |
| 14 | greenfield | opus | Maintainer decision stands. 63 opus greenfield dispatches at about 552k tokens, all completed; nothing contradicts it. | M (Chris 2026-10-28, KIT-D108), A (choosing-a-model: Opus for complex systems engineering) |
| 15 | deep | fable (explicit only) | Confirmed. Fable 5.2 leads Opus 5.5 on long-horizon work (Fermat formalization 100% against 26% at 18 hours; FrontierCode 49.1% against 45.5%) at 2x price; explicit request only. | A (announcement 2026-11-09, models overview 2026-12-02), B (CodeRabbit 2026-11-20) |

## Sources
- A: https://platform.claude.com/docs/en/models/overview (fetched 2026-12-02)
- A: https://platform.claude.com/docs/en/about-claude/models/choosing-a-model (fetched 2026-12-02)
- A: https://platform.claude.com/docs/en/models/fable-5-2/overview (fetched 2026-12-02)
- A: https://www.anthropic.com/claude-fable-and-mythos-5-2 (fetched 2026-12-02)
- B: https://www.coderabbit.ai/blog/fable-5-2-vs-gpt-6-2-astra-sol (2026-11-20)
- B: https://coderabbit.ai/blog/sonnet-5-5-model-review (2026-09-28)
- B/C: https://openrouter.ai/blog/insights/claude-opus-vs-sonnet-vs-haiku/ (2026-10-30)
- Ledger: `.ai/dispatch-outcomes.jsonl` of claude-kit, road-generator and groovegrid, 2026-11-25 to 2026-12-02
- M: KIT-D171, KIT-D098, KIT-D108, KIT-D179 (rows carried from 2026-11-25)

## Exceptions
- None: no family change is proposed and every alias resolves.
- Information for Chris: Fable 5.2 at High effort matches Opus 5.5 at Max at about half the cost per task, yet Opus 5.5 at its default effort remains the cheaper landing; the table keeps Fable as plan fallback and deep only.
- Information for Chris: the asset row's maintainer decision (no Fable) now meets Anthropic's geometry result for Fable 5.2 (BenchCAD 2.1); the row stays on opus on his decision and cost.
- local-qwen: lane unprobed.
- No hands-on report found on Opus 5.5 against Sonnet 5.5 for spatial or 3D asset work, or on Haiku 5.5 for the run-monitor role.
