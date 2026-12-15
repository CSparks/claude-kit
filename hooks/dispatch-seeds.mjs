// seeds-for-critique — a dispatch check for dispatch-guard (KIT-T1784). A procedural asset judged on one seed says nothing
// about the generator: a brief that sends one for critique or review names at least MIN_SEEDS seeds or the spread they
// cover (a census, a sweep, every seed), or says why the asset is not procedural. A brief with no procedural asset or no
// critique order passes, so a project with no such work never meets it.
//
//   seedsBlock({ root, input, prompt, footer }) -> block message | null (check `seeds-for-critique`)
//   seedsNamed(prompt) -> how many seeds the brief names (Infinity for a named spread, 0 for none)
//   procedural(prompt) / critiqueOrder(prompt) -> boolean
//
// A sentence about code or engine cost is no critique order unless it also asks for a critique or screenshots (KIT-T1942).
//
// Escape: `[not-procedural: <why the asset is hand-made or one fixed mesh>]` in the prompt.

import { TOKENS } from './lib/gate-tokens.mjs';

export const SEEDS_CHECK = 'seeds-for-critique';
export const MIN_SEEDS = 12;
const NOT_PROCEDURAL = TOKENS.notProcedural.pattern;
const REVIEWER_TYPE = /(?:^|:)visual-reviewer$/i;
const PROCEDURAL = /\b(?:procedural(?:ly)?|generated|generator|generative|seeds?|seeded)\b/i;
const ASSET = /\b(?:assets?|props?|models?|mesh(?:es)?|buildings?|houses?|cottages?|trees?|plants?|rocks?|vehicles?|cars?|lamps?|fences?|hedges?|furniture|textures?|terrain|characters?|creatures?|streets?|roads?|towns?|cit(?:y|ies)|worlds?|levels?)\b/i;
const LOOKS = 'looks?|appearance|visuals?|screenshots?|captures?|renders?|views?|shots?|art|quality';
const CRITIQUE = new RegExp(
  `\\bcritiqu\\w+|\\bcritic\\b|\\bvisual[- ]review\\w*|\\bfor review\\b|\\b(?:review|judge|assess|evaluate)\\w*\\b[^.\\n]{0,60}\\b(?:${LOOKS})\\b|\\b(?:screenshots?|captures?|renders?)\\b[^.\\n]{0,60}\\b(?:review|critique|judge|assess)\\w*`,
  'i',
);
const NUMBER_WORDS = { dozen: 12, twelve: 12, fourteen: 14, sixteen: 16, twenty: 20, thirty: 30, forty: 40, fifty: 50, hundred: 100 };
const NUMBER_WORD = Object.keys(NUMBER_WORDS).join('|');
const COUNT = new RegExp(`\\b(\\d+|${NUMBER_WORD})\\s+(?:(?:different|distinct|random|varied)\\s+)?(?:seeds?|variants?|samples?)\\b`, 'gi');
const RANGE = /\bseeds?\s*[:=]?\s*(\d+)\s*(?:-|–|\.\.|to|through)\s*(\d+)/gi;
const LIST = /\bseeds?\s*[:=]?\s*((?:\d+\s*,\s*)+\d+)/gi;
const SPREAD = /\b(?:every|all|each)\s+seeds?\b|\bseeds?\b[^.\n]{0,40}\b(?:spread|sweep|census|range)\b|\b(?:spread|sweep|census)\b[^.\n]{0,40}\bseeds?\b|\bseed (?:spread|sweep|census)\b/i;

const toCount = (word) => (/^\d+$/.test(word) ? Number(word) : NUMBER_WORDS[word.toLowerCase()]);

/** How many seeds the brief names: the largest count, range width or list length; Infinity for a named spread; 0 for none. */
export function seedsNamed(prompt) {
  const text = String(prompt || '');
  if (SPREAD.test(text)) return Infinity;
  const counts = [
    ...[...text.matchAll(COUNT)].map((m) => toCount(m[1])),
    ...[...text.matchAll(RANGE)].map((m) => Math.abs(Number(m[2]) - Number(m[1])) + 1),
    ...[...text.matchAll(LIST)].map((m) => m[1].split(',').length),
  ];
  return counts.length ? Math.max(...counts) : 0;
}

export const procedural = (prompt) => PROCEDURAL.test(String(prompt || ''));

// A sentence about code or engine cost (a review of scheduling code, a reflection-capture timing) judges no asset's look,
// unless it also names a plain critique or screenshots.
const CODE_SENSE = /\b(?:code|diffs?|patch(?:es)?|commits?|crates?|modules?|functions?|implementation|schedul\w*|performance|latency|cpu|gpu|frame[- ]?times?|cache|threads?|rescan\w*|refactor\w*|bugs?)\b/i;
const PLAIN_CRITIQUE = /\bcritiqu\w+|\bcritic\b|\bvisual[- ]review\w*|\bscreenshots?\b/i;
const SENTENCE_END = /[.\n]+/;

/** True when a sentence orders a critique or review of looks; a sentence about code or cost counts only with a plain critique. */
export const critiqueOrder = (prompt) => String(prompt || '').split(SENTENCE_END)
  .filter((sentence) => PLAIN_CRITIQUE.test(sentence) || !CODE_SENSE.test(sentence))
  .some((sentence) => CRITIQUE.test(sentence));

export function seedsBlock({ input, prompt, footer }) {
  const type = String(input.subagent_type || input.agent_type || '').trim();
  const text = String(prompt || '');
  if (NOT_PROCEDURAL.test(text) || !procedural(text)) return null;
  if (!(REVIEWER_TYPE.test(type) || (critiqueOrder(text) && ASSET.test(text)))) return null;
  if (seedsNamed(text) >= MIN_SEEDS) return null;
  return [
    `BLOCKED: this brief sends a procedural asset for critique with fewer than ${MIN_SEEDS} seeds named (${seedsNamed(text)} found).`,
    '  One seed shows one output of the generator, never the generator.',
    `Fix: name at least ${MIN_SEEDS} seeds or the spread they cover, e.g. "critique on seeds 0-11" or "every seed of the census".`,
    'A hand-made or fixed asset instead carries [not-procedural: <why>].',
    '',
    footer,
  ].join('\n');
}
