// ui-framework-first — a dispatch check for dispatch-guard. UI, HUD, menu and screen work belongs to the
// framework specialist (claude-kit:rg-ui-engineer) or carries the framework-first check: where the
// repo carries the rapid-game framework, a brief that sizes or lays out UI and goes to a generic agent
// is blocked until it names the framework mechanism it reuses. A read-only agent builds no UI and passes.
// A UI noun and a sizing word count only within one clause (a few words apart); file names and identifiers are ignored.
// A game-asset, props or townplan writer whose [paths:] all sit outside UI crates is judged on unmistakable UI words only
// (hud, ui, menu, widget, button, label with font size, padding, margin, text fitting). The block names the matched words.
//
//   uiBlock({ root, input, prompt, footer }) -> block message | null (check `ui-framework-first`)
//   uiMatch(prompt, { strictOnly }) -> { noun, sizing } | null     uiWork(prompt) -> boolean
//
// Escape: `[ui-framework-checked: <the rg-ui mechanism reused, or why none applies>]` in the prompt.

import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { TOKENS } from './lib/gate-tokens.mjs';
import { readOnlyDispatch } from './dispatch-readonly.mjs';
import { declaredPaths } from './dispatch-broker.mjs';

export const UI_CHECK = 'ui-framework-first';
const CHECKED = TOKENS.uiFrameworkChecked.pattern;
const UI_NOUN = /\b(?:hud|ui|menu|menus|screen|screens|panel|widget|overlay)\b/i;
// Sizing words by how strongly they signal UI; graphics and level briefs use the loose ones for other things.
const SIZING_UI = ['font[- ]size', 'val::px', 'ppu', 'margin', 'padding', 'safe area'];
const SIZING_LOOSE = ['px', 'pixels?', 'gap', 'anchor', 'scale', 'resolution'];
const SIZING_LAYOUT = ['layout'];
// A brief carrying one of these vocabularies is not about UI frames: the sizing groups it names mean
// something else there (a floor plan, a pixel probe) and are dropped; UI-only words still count.
const CONTEXTS = [
  { vocab: /\b(?:procedural(?:ly)?|dungeons?|rooms?|levels?|world[- ]?gen(?:eration)?|tilemaps?|floor ?plans?|chunks?)\b/i, drops: [SIZING_LAYOUT] },
  { vocab: /\b(?:shaders?|wgsl|glsl|sky|skybox|clouds?|raymarch(?:ing|ed)?|fragment|vertex|rg-graphics|renderer|rendering|gpu|volumetric|atmosphere|lighting|textures?|meshes|mesh)\b/i, drops: [SIZING_LAYOUT, SIZING_LOOSE] },
];
const sizingWords = (text) => {
  const dropped = CONTEXTS.filter((c) => c.vocab.test(text)).flatMap((c) => c.drops);
  const kept = [SIZING_UI, SIZING_LOOSE, SIZING_LAYOUT].filter((group) => !dropped.includes(group));
  return new RegExp(`\\b(?:${kept.flat().join('|')})\\b`, 'i');
};
// A UI noun and a sizing word describe UI work only when they sit in the same clause: a long brief holds both
// words far apart (a "debug overlay" bullet, a "safety margin" bullet) without sizing any UI.
const NEAR_WORDS = 8;
const CLAUSE_BREAK = /[.;!?\n]\s/;
// File names and code identifiers (screens.rs, menu_pad, hud/mod.rs) name code, not a UI being built.
const CODE_TOKEN = /\S*(?:[_/\\]|\.[a-z]{1,5}\b)\S*/gi;
// The first UI noun and sizing word that sit in one clause, as { noun, sizing } (the words as written), or null.
const nearEachOther = (text, noun, sizing) => {
  const nouns = [...text.matchAll(new RegExp(noun.source, 'gi'))];
  const sizes = [...text.matchAll(new RegExp(sizing.source, 'gi'))];
  for (const n of nouns) {
    for (const s of sizes) {
      const span = text.slice(Math.min(n.index, s.index), Math.max(n.index, s.index));
      if (span.split(/\s+/).length <= NEAR_WORDS + 1 && !CLAUSE_BREAK.test(span)) return { noun: n[0], sizing: s[0] };
    }
  }
  return null;
};
const SPECIALIST = /(?:^|:)rg-ui-engineer$/i;
// patch-worker writes through the broker, so it builds UI although its own Write tool is confined.
const PATCH_WORKER = /(?:^|:)patch-worker$/i;

// A writer of game assets, props or settlement layout, with every declared path outside UI crates, builds geometry: panel, screen,
// overlay, layout, frame and gap there mean a prop's parts. Only unmistakable UI vocabulary still counts for it (KIT-T1726).
const ASSET_WRITER = /(?:^|:)(?:game-asset-artist|rg-townplan|rg-props[\w-]*|props[\w-]*)$/i;
const UI_PATH_SEGMENT = /^(?:rg-ui[\w-]*|[\w-]*-ui|ui|hud|menus?|screens?)$/i;
const STRONG_NOUN = /\b(?:hud|ui|menus?|widgets?|buttons?|labels?)\b/i;
const STRONG_SIZING = new RegExp(`\\b(?:${[...SIZING_UI, 'text fit(?:ting)?', 'fit-text'].join('|')})\\b`, 'i');

function pathsOutsideUi(prompt, root) {
  const paths = declaredPaths(prompt, root);
  return Boolean(paths) && paths.every((p) => p !== '*' && !p.split('/').some((segment) => UI_PATH_SEGMENT.test(segment)));
}

/** The UI noun and sizing word that make a brief UI work, as { noun, sizing }, or null; `strictOnly` keeps unmistakable UI words only. */
export function uiMatch(prompt, { strictOnly = false } = {}) {
  const text = String(prompt || '').replace(CODE_TOKEN, ' ');
  return strictOnly ? nearEachOther(text, STRONG_NOUN, STRONG_SIZING) : nearEachOther(text, UI_NOUN, sizingWords(text));
}

export const uiWork = (prompt) => uiMatch(prompt) !== null;

export function uiBlock({ root, input, prompt, footer }) {
  const type = String(input.subagent_type || input.agent_type || '').trim();
  if (SPECIALIST.test(type) || CHECKED.test(prompt)) return null;
  if (!PATCH_WORKER.test(type) && readOnlyDispatch(root, type, prompt)) return null;
  if (!existsSync(join(root, 'rapid-game'))) return null;
  const match = uiMatch(prompt, { strictOnly: ASSET_WRITER.test(type) && pathsOutsideUi(prompt, root) });
  if (!match) return null;
  return [
    'BLOCKED: this brief sizes or lays out UI, and the rapid-game framework owns that.',
    `  agent: ${type || '(default)'}`,
    `  matched: "${match.noun}" with "${match.sizing}" in one clause (a UI noun and a sizing word)`,
    '',
    'UI mechanisms (frames, tokens, fit-text, nav, lint) live in rg-ui / rg-ui-bevy, with proportional defaults:',
    'a game states intent, never pixels. Read rapid-game/docs/CRATES.md and UI_MANIFESTO.md before building any of it in the game.',
    '',
    'Fix: dispatch claude-kit:rg-ui-engineer (it builds the mechanism in the framework), or add',
    '[ui-framework-checked: <the rg-ui mechanism this reuses, or why none applies>] to the prompt.',
    '',
    footer,
  ].join('\n');
}
