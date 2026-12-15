#!/usr/bin/env node
// dispatch-seeds.test.mjs — the seeds-for-critique dispatch check (KIT-T1784): a brief that sends a procedural asset for
// critique or review names at least 12 seeds or the spread it covers, or says why the asset is not procedural.
// Run: node hooks/dispatch-seeds.test.mjs

import { ignoreFile, expect, finish, makeRepo, run } from './dispatch-guard-harness.mjs';
import { SEEDS_CHECK, MIN_SEEDS, seedsBlock, seedsNamed, procedural, critiqueOrder } from './dispatch-seeds.mjs';
import { TOKENS } from './lib/gate-tokens.mjs';

const repo = makeRepo();
const block = (type, prompt) => seedsBlock({ root: repo, input: { subagent_type: type }, prompt, footer: `check ${SEEDS_CHECK}` });
const REVIEWER = 'claude-kit:visual-reviewer';
const ARTIST = 'claude-kit:game-asset-artist';

const BLOCKED = [
  ['one seed for a critique', REVIEWER, 'Critique the generated cottage at seed 42 from three views.'],
  ['a critique with no seed named', REVIEWER, 'Review the procedural fence prop: capture it from the front and the side.'],
  ['a review order to the artist', ARTIST, 'Send the procedural street lamp for critique after the next tweak.'],
  ['six seeds is too few', REVIEWER, 'Critique the procedural houses, seeds 0-5.'],
  ['three listed seeds', REVIEWER, 'Critique the generated trees: seeds 3, 7, 11.'],
  ['the reviewer type implies the critique', REVIEWER, 'Look at the generated cottage.'],
  ['screenshots reviewed', ARTIST, 'Take screenshots of the procedural fence prop and review them.'],
  ['eleven is one short', REVIEWER, 'Critique the procedural hedge on 11 seeds.'],
];
for (const [name, type, prompt] of BLOCKED) expect(`blocks ${name}`, block(type, prompt) === null ? 0 : 2, 2);

const PASSING = [
  ['sixteen seeds', REVIEWER, 'Critique the procedural houses on 16 seeds.'],
  ['exactly twelve seeds', REVIEWER, 'Critique the generated trees on 12 seeds.'],
  ['a seed range of twelve', REVIEWER, 'Critique the procedural houses, seeds 0-11.'],
  ['a seed range with dots', REVIEWER, 'Critique the procedural houses, seeds 100..131.'],
  ['twelve listed seeds', REVIEWER, 'Critique the generated trees: seeds 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12.'],
  ['a number word', REVIEWER, 'Critique the procedural lamps on sixteen seeds.'],
  ['a dozen', ARTIST, 'Send the procedural street lamp for critique across a dozen seeds.'],
  ['a stated spread', REVIEWER, 'Critique the generated cottages over the full seed spread of the census.'],
  ['every seed', REVIEWER, 'Critique the procedural fence on every seed of the sweep.'],
  ['the not-procedural tag', REVIEWER, 'Critique the generated-looking cottage render. [not-procedural: hand-modelled in Blender, one fixed mesh]'],
  ['a hand-made asset', REVIEWER, 'Critique the hand-modelled lamp prop screenshots.'],
  ['a build brief with no critique', ARTIST, 'Build the procedural fence generator and add a seed parameter.'],
  ['a code review of generated files', 'claude-kit:code-reviewer', 'Review the diff of the generated hook files for naming.'],
  ['no procedural work', REVIEWER, 'Critique the title screen layout.'],
];
for (const [name, type, prompt] of PASSING) expect(`passes ${name}`, block(type, prompt) === null ? 0 : 2, 0);

// KIT-T1942: a performance brief and a code review that only use asset and generator words send no asset for critique.
const PERFORMANCE_BRIEF = 'Reflection-capture performance: measure why the rg-reflections idle rescan re-renders the generated probe captures of the world every frame, and assess the capture cost per view.';
const CODE_REVIEW_BRIEF = 'Read-only review of the streaming scheduling code in rg-physics: review the chunk generator for load quality on the world terrain.';
const PROP_CRITIQUE_BRIEF = 'Critique the generated prop: look at it from the front and the side.';
expect('KIT-T1942: a reflection-capture performance brief passes', block(ARTIST, PERFORMANCE_BRIEF) === null ? 0 : 2, 0);
expect('KIT-T1942: a read-only review of streaming scheduling code passes', block('claude-kit:code-reviewer', CODE_REVIEW_BRIEF) === null ? 0 : 2, 0);
expect('KIT-T1942 control: a critique of a generated prop with no seeds named is still blocked', block(ARTIST, PROP_CRITIQUE_BRIEF) === null ? 0 : 2, 2);
expect('KIT-T1942 control: a critique sentence beside a code sentence still counts', block(ARTIST, `${CODE_REVIEW_BRIEF} Then critique the generated cottage from three views.`) === null ? 0 : 2, 2);

expect('an empty tag does not count',block(REVIEWER, 'Critique the generated cottage at seed 42. [not-procedural: ]') === null ? 0 : 2, 2);

const message = block(REVIEWER, 'Critique the generated cottage at seed 42.') || '';
expect('the block names the minimum', message.includes(`${MIN_SEEDS} seeds`) ? 0 : 1, 0);
expect('the block gives the exact text that satisfies it', message.includes('seeds 0-11') && message.includes('[not-procedural:') ? 0 : 1, 0);
expect('the block is short', message.split('\n').length <= 12 ? 0 : 1, 0);

expect('seedsNamed counts a range', seedsNamed('seeds 0-15'), 16);
expect('seedsNamed counts a list', seedsNamed('seeds 3, 7, 11'), 3);
expect('seedsNamed reads a plain count', seedsNamed('on 20 seeds'), 20);
expect('seedsNamed reads a spread as unbounded', seedsNamed('the seed census'), Infinity);
expect('seedsNamed is 0 without seeds', seedsNamed('critique it'), 0);
expect('procedural sees generator words', procedural('the generated cottage') && procedural('a procedural prop') && !procedural('a hand-made prop'), true);
expect('critiqueOrder sees critique and review of looks', critiqueOrder('critique the prop') && critiqueOrder('review the screenshots') && !critiqueOrder('build the prop'), true);
expect('the tag token matches its form', TOKENS.notProcedural.pattern.test('[not-procedural: fixed mesh]') ? 0 : 1, 0);

// Through the guard: the check is wired, ids the failing check, and an excluded path silences it.
const send = (dir, prompt) => run(dir, { subagent_type: REVIEWER, model: 'opus', prompt });
const seeds = (r) => r.code === 2 && r.err.includes(SEEDS_CHECK);
expect('the guard blocks a one-seed critique', seeds(send(repo, 'Critique the generated cottage at seed 42.')), true);
expect('the guard passes sixteen seeds', seeds(send(repo, 'Critique the generated cottage on 16 seeds.')), false);
ignoreFile(repo, SEEDS_CHECK);
expect('an ignore entry silences the guard', seeds(send(repo, 'Critique the generated cottage at seed 42.')), false);

finish();
